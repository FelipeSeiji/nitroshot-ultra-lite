use std::{
    fs::File,
    io::{BufReader, Write},
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    process::Command,
};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Point = (i32, i32);
#[derive(Clone, Copy)]
struct Mark(u16, Point, Point);
struct Image {
    w: i32,
    h: i32,
    rows: File,
    row: Vec<u8>,
    marks: Vec<Mark>,
}
impl Image {
    fn open(path: &Path) -> Result<Self> {
        let mut dec = png::Decoder::new(BufReader::new(File::open(path)?));
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info()?;
        let (w, h) = reader.info().size();
        if w > 16384 || h > 65535 || w * h > 100_000_000 {
            return Err("Imagem grande demais".into());
        }
        let rows = tempfile::tempfile_in(cache_dir()).or_else(|_| tempfile::tempfile())?;
        rows.set_len((w * h * 4) as u64)?;
        let mut row = vec![0; w as usize * 4];
        let channels = reader.output_color_type().0.samples();
        // Adam7 offsets and strides, in pass order. Keep only one RGBA row resident.
        let passes: &[(usize, usize, usize, usize)] = if reader.info().interlaced {
            &[
                (0, 0, 8, 8),
                (4, 0, 8, 8),
                (0, 4, 4, 8),
                (2, 0, 4, 4),
                (0, 2, 2, 4),
                (1, 0, 2, 2),
                (0, 1, 1, 2),
            ]
        } else {
            &[(0, 0, 1, 1)]
        };
        for &(x0, y0, dx, dy) in passes {
            if x0 >= w as usize {
                continue;
            }
            for y in (y0..h as usize).step_by(dy) {
                let offset = (y * row.len()) as u64;
                if dx > 1 {
                    rows.read_exact_at(&mut row, offset)?;
                }
                let data = reader.next_row()?.ok_or("PNG incompleto")?;
                for (x, p) in (x0..w as usize)
                    .step_by(dx)
                    .zip(data.data().chunks_exact(channels))
                {
                    let rgba = match p {
                        [g] => [*g, *g, *g, 255],
                        [g, a] => [*g, *g, *g, *a],
                        [r, g, b] => [*r, *g, *b, 255],
                        [r, g, b, a] => [*r, *g, *b, *a],
                        _ => return Err("PNG inválido".into()),
                    };
                    row[4 * x..4 * x + 4].copy_from_slice(&rgba);
                }
                rows.write_all_at(&row, offset)?;
            }
        }
        reader.finish()?;
        Ok(Self {
            w: w as _,
            h: h as _,
            rows,
            row,
            marks: vec![],
        })
    }
    fn compose(&mut self, y: i32, preview: bool) -> Result<()> {
        self.rows
            .read_exact_at(&mut self.row, y as u64 * self.w as u64 * 4)?;
        let mut paint = |x: i32, c: [u8; 4]| {
            if (0..self.w).contains(&x) {
                self.row[x as usize * 4..x as usize * 4 + 4].copy_from_slice(&c)
            }
        };
        let red = [235, 38, 31, 255];
        for &Mark(tool, (x, t), (u, v)) in &self.marks {
            let (l, r, a, b) = (x.min(u), x.max(u), t.min(v), t.max(v));
            match tool {
                2 if (a..b).contains(&y) => {
                    for j in l..r {
                        paint(j, [0, 0, 0, 255])
                    }
                }
                1 if (a - 26..=b + 26).contains(&y) => {
                    let mut line = |x: i32, t: i32, u: i32, v: i32| {
                        for yy in y - 2..=y + 2 {
                            if yy < t.min(v) || yy > t.max(v) {
                                continue;
                            }
                            let at = |z: f64| {
                                if t == v {
                                    x
                                } else {
                                    (x as f64
                                        + (u - x) as f64
                                            * ((z - t as f64) / (v - t) as f64).clamp(0., 1.))
                                    .round() as i32
                                }
                            };
                            let (i, j) = if t == v {
                                (x, u)
                            } else {
                                (at(yy as f64 - 0.5), at(yy as f64 + 0.5))
                            };
                            for k in i.min(j) - 2..=i.max(j) + 2 {
                                paint(k, red)
                            }
                        }
                    };
                    line(x, t, u, v);
                    let angle = ((v - t) as f64).atan2((u - x) as f64);
                    for f in [angle - 0.45, angle + 0.45] {
                        line(u, v, u - (22. * f.cos()) as i32, v - (22. * f.sin()) as i32)
                    }
                }
                0 | 3 if (tool == 0 || preview) && (a - 2..=b + 2).contains(&y) => {
                    for j in l - 1..=r + 1 {
                        if (y - a).abs() < 2
                            || (y - b).abs() < 2
                            || (j - l).abs() < 2
                            || (j - r).abs() < 2
                        {
                            paint(j, if tool == 0 { red } else { [50, 223, 178, 255] })
                        }
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
    fn save(&mut self, path: &Path) -> Result<PathBuf> {
        let (x, y, w, h) = self
            .marks
            .iter()
            .rev()
            .find_map(|&Mark(k, (x, y), (u, v))| {
                (k == 3 && x != u && y != v).then_some((
                    x.min(u),
                    y.min(v),
                    (u - x).abs(),
                    (v - y).abs(),
                ))
            })
            .unwrap_or((0, 0, self.w, self.h));
        let mut output = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        {
            let mut enc = png::Encoder::new(&mut output, w as _, h as _);
            enc.set_color(png::ColorType::Rgba);
            enc.set_compression(png::Compression::Fast);
            let mut header = enc.write_header()?;
            let mut writer = header.stream_writer()?;
            for i in y..y + h {
                self.compose(i, false)?;
                writer.write_all(&self.row[(x * 4) as usize..((x + w) * 4) as usize])?
            }
            writer.finish()?;
            header.finish()?;
        }
        for n in 1..10000 {
            let mut name = path.file_stem().unwrap().to_owned();
            name.push(format!("-editada-{n}.png"));
            let dest = path.with_file_name(name);
            match output.persist_noclobber(&dest) {
                Ok(_) => return Ok(dest),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => output = e.file,
                Err(e) => return Err(e.into()),
            }
        }
        Err("Sem nome disponível".into())
    }
}
fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
}
fn main() -> Result<()> {
    let path = if let Some(p) = std::env::args_os().nth(1) {
        PathBuf::from(p)
    } else {
        let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME")?);
        let picker = home.join(".local/bin/nitro-dialog");
        let dir = home.join("Imagens/NitroShot");
        let res = Command::new(if picker.is_file() {
            picker
        } else {
            "kdialog".into()
        })
        .arg("--getopenfilename")
        .arg(if dir.is_dir() { dir } else { home })
        .arg("PNG (*.png *.PNG)")
        .output()?;
        if !res.status.success() {
            return Ok(());
        }
        PathBuf::from(String::from_utf8(res.stdout)?.trim_end_matches('\n'))
    };
    let mut img = Image::open(&path)?;
    let (c, s) = x11rb::connect(None)?;
    let screen = &c.setup().roots[s];
    if screen.root_depth != 24
        || !c
            .setup()
            .pixmap_formats
            .iter()
            .any(|f| f.depth == 24 && f.bits_per_pixel == 32)
    {
        return Err("Requer X11 de 24 bits".into());
    }
    let scale = 1f64.min(1050. / img.w as f64).min(650. / img.h as f64);
    let (dw, dh) = (
        ((img.w as f64 * scale) as i32).max(1),
        ((img.h as f64 * scale) as i32).max(1),
    );
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    c.create_window(
        24,
        win,
        screen.root,
        0,
        0,
        dw.max(630) as _,
        (dh + 44) as _,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &CreateWindowAux::new()
            .background_pixel(0x101724)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE,
            ),
    )?
    .check()?;
    c.create_gc(gc, win, &CreateGCAux::new())?;
    let atom = |name: &[u8]| -> Result<u32> { Ok(c.intern_atom(false, name)?.reply()?.atom) };
    let quit = atom(b"WM_DELETE_WINDOW")?;
    c.change_property32(
        PropMode::REPLACE,
        win,
        atom(b"WM_PROTOCOLS")?,
        AtomEnum::ATOM,
        &[quit],
    )?;
    let title = |t: &str| -> Result<()> {
        c.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            t.as_bytes(),
        )?;
        Ok(())
    };
    title("NitroShot | Editar PNG")?;
    c.map_window(win)?;
    let mut tool = 0;
    let mut down = None;
    let point = move |x: i16, y: i16| {
        let map = |z: i32, d: i32, n: i32| if z >= d - 1 { n } else { z.max(0) * n / d };
        (map(x as _, dw, img.w), map(y as i32 - 44, dh, img.h))
    };
    let mut line = vec![0; dw as usize * 4];
    loop {
        c.flush()?;
        let action = match c.wait_for_event()? {
            Event::ClientMessage(e) if e.data.as_data32()[0] == quit => break,
            Event::Expose(e) if e.count == 0 => 6,
            Event::KeyPress(e) => match c.get_keyboard_mapping(e.detail, 1)?.reply()?.keysyms[0] {
                0xff1b => break,
                122 => 4,
                115 => 5,
                _ => continue,
            },
            Event::ButtonPress(e) if e.detail == 1 && e.event_y < 44 => (e.event_x as u16) / 104,
            Event::ButtonPress(e) if e.detail == 1 && (e.event_x as i32) < dw => {
                down = Some(point(e.event_x, e.event_y));
                continue;
            }
            Event::ButtonRelease(e) if e.detail == 1 && down.is_some() => {
                let start = down.take().unwrap();
                if img.marks.len() < 1024 {
                    img.marks
                        .push(Mark(tool, start, point(e.event_x, e.event_y)))
                } else {
                    title("Limite de 1024 marcas")?
                }
                6
            }
            _ => continue,
        };
        match action {
            0..=3 => tool = action,
            4 => {
                img.marks.pop();
            }
            5 => {
                match img.save(&path) {
                    Ok(p) => title(&p.to_string_lossy())?,
                    Err(e) => title(&format!("Erro: {e}"))?,
                }
                continue;
            }
            6 => (),
            _ => continue,
        }
        for (i, label) in [
            "Retangulo",
            "Seta",
            "Cobrir",
            "Recortar",
            "Desfazer",
            "Salvar copia",
        ]
        .iter()
        .enumerate()
        {
            let x = 5 + 104 * i as i16;
            c.change_gc(
                gc,
                &ChangeGCAux::new().foreground(if tool == i as u16 { 0x20755a } else { 0x2d4055 }),
            )?;
            c.poly_fill_rectangle(
                win,
                gc,
                &[Rectangle {
                    x,
                    y: 6,
                    width: 99,
                    height: 32,
                }],
            )?;
            c.change_gc(gc, &ChangeGCAux::new().foreground(0xffffff))?;
            c.image_text8(win, gc, x + 8, 26, label.as_bytes())?;
        }
        if action < 4 {
            continue;
        }
        for y in 0..dh {
            img.compose(y * img.h / dh, true)?;
            for x in 0..dw {
                let p = &img.row[(x * img.w / dw * 4) as usize..];
                let a = p[3] as u32;
                for k in 0..3 {
                    line[x as usize * 4 + k] = ((p[2 - k] as u32 * a + 30 * (255 - a)) / 255) as u8
                }
            }
            c.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                dw as _,
                1,
                0,
                (y + 44) as _,
                0,
                24,
                &line,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_keeps_original_and_masks_crop() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("image.png");
        let mut enc = png::Encoder::new(File::create(&path)?, 8, 6);
        enc.set_color(png::ColorType::Rgba);
        let mut wr = enc.write_header()?;
        wr.write_image_data(&[255; 192])?;
        wr.finish()?;
        let mut img = Image::open(&path)?;
        img.marks.push(Mark(2, (1, 1), (3, 3)));
        img.marks.push(Mark(3, (6, 5), (1, 1)));
        let saved = img.save(&path)?;
        assert_ne!(img.save(&path)?, saved);
        let mut new = Image::open(&saved)?;
        assert_eq!((new.w, new.h), (5, 4));
        new.compose(0, false)?;
        assert_eq!(&new.row[0..4], &[0, 0, 0, 255]);
        assert_eq!(&new.row[8..12], &[255; 4]);
        assert_eq!(Image::open(&path)?.w, 8);
        Ok(())
    }
}
