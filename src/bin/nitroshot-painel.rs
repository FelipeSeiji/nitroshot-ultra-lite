#![no_std]
#![no_main]
#[path = "../adaptive.rs"]
mod adaptive;
use core::ffi::CStr;
use nitro::{Fd, Wire};
#[panic_handler]
fn fail(_: &core::panic::PanicInfo) -> ! {
    unsafe { libc::_exit(1) }
}
const W: u32 = 344;
const H: u32 = 366;
fn label(w: &mut Wire, op: u32, s: &str) {
    let mut b = [0u32; 16];
    b[0] = s.len() as u32 + 1;
    unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), b[1..].as_mut_ptr().cast(), s.len()) }
    w.send(11, op, &b[..2 + s.len() / 4]);
}
fn draw(w: &mut Wire, id: u32, opts: u32, focus: u32, old: Option<(u32, u32)>) {
    let size = W * H * 4;
    let fd = Fd(unsafe { libc::memfd_create(c"NitroShot".as_ptr(), 1) });
    // Use fewer pages for normal redraws. Batch more rows under CPU contention.
    let pressure = adaptive::pressure();
    let batch = match pressure {
        2 => 4,
        0 => 2,
        _ => 1,
    };
    let mut rows = [[0u32; 344]; 4];
    let mut y = 0usize;
    let mut x = 0usize;
    for run in include_bytes!("../../panel.rle").chunks_exact(6) {
        let mut n = u16::from_le_bytes([run[0], run[1]]) as usize;
        let color = u32::from_le_bytes(run[2..].try_into().unwrap());
        while n > 0 {
            let row = &mut rows[y % batch];
            let count = n.min(344 - x);
            row[x..x + count].fill(color);
            x += count;
            n -= count;
            if x == 344 {
                for j in 0..2 {
                    let top = 242 + 40 * j;
                    if opts & (1 << j) != 0 && (top..top + 14).contains(&y) {
                        row[28..42].fill(0xff61e3bf)
                    }
                }
                if focus < 3
                    && ((78 + 54 * focus as usize)..(100 + 54 * focus as usize)).contains(&y)
                {
                    row[307..310].fill(if focus == 0 { 0xff10242a } else { 0xff61e3bf })
                }
                if focus == 3 || focus == 4 {
                    let t = 248 + 40 * (focus as usize - 3);
                    if (t..t + 2).contains(&y) {
                        row[307..310].fill(0xff61e3bf)
                    }
                }
                y += 1;
                if y % batch == 0 || y == H as usize {
                    let bytes = ((y - 1) % batch + 1) * W as usize * 4;
                    let mut sent = 0;
                    while sent < bytes {
                        let n = unsafe {
                            libc::write(
                                fd.0,
                                rows.as_ptr().cast::<u8>().add(sent).cast(),
                                bytes - sent,
                            )
                        };
                        assert!(n > 0);
                        sent += n as usize;
                    }
                }
                x = 0;
            }
        }
    }
    assert!(y == 366 && x == 0);
    w.message(5, 0, &[id, size], Some(fd.0));
    w.send(id, 0, &[id + 1, 0, W, H, 4 * W, 0]);
    w.send(id, 1, &[]);
    w.send(9, 1, &[id + 1, 0, 0]);
    // The replacement buffer is complete; only these markers differ.
    if let Some((prior, previous)) = old {
        if prior != opts {
            w.send(9, 2, &[28, 242, 14, 54]);
        }
        if focus != previous {
            w.send(9, 2, &[307, 78, 3, 212]);
        }
    } else {
        w.send(9, 2, &[0, 0, W, H]);
    }
    w.send(9, 6, &[]);
    w.send(id + 1, 0, &[]);
}
fn hit((x, y): (i32, i32)) -> u32 {
    if (284..326).contains(&x) && (10..53).contains(&y) {
        return 5;
    }
    if !(20..324).contains(&x) {
        return 6;
    }
    match y {
        66..=111 => 0,
        120..=165 => 1,
        174..=219 => 2,
        230..=268 => 3,
        270..=308 => 4,
        _ => 6,
    }
}
unsafe fn launch(mode: &CStr, opts: u32) -> ! {
    let mut path = [0; 4096];
    let home = libc::getenv(c"HOME".as_ptr());
    assert!(!home.is_null());
    let n = libc::snprintf(
        path.as_mut_ptr(),
        4096,
        c"%s/.local/bin/nitroshot".as_ptr(),
        home,
    );
    assert!((1..4096).contains(&n));
    let args = [
        path.as_ptr(),
        mode.as_ptr(),
        if opts & 2 != 0 { c"copiar" } else { c"salvar" }.as_ptr(),
        if opts & 1 != 0 { c"3000" } else { c"350" }.as_ptr(),
        core::ptr::null(),
    ];
    libc::execv(path.as_ptr(), args.as_ptr());
    libc::_exit(1)
}
#[no_mangle]
pub extern "C" fn main() -> i32 {
    let mut w = Wire::connect(&[
        "wl_compositor",
        "wl_shm",
        "wl_seat",
        "xdg_wm_base",
        "wp_cursor_shape_manager_v1",
    ]);
    w.send(4, 0, &[9]);
    w.send(7, 2, &[10, 9]);
    w.send(10, 1, &[11]);
    label(&mut w, 2, "NitroShot | E Editar | G Gravar");
    label(&mut w, 3, "nitroshot");
    w.send(11, 7, &[W, H]);
    w.send(11, 8, &[W, H]);
    w.send(6, 0, &[12]);
    w.send(6, 1, &[13]);
    w.send(8, 1, &[14, 12]);
    w.send(9, 6, &[]);
    let (mut opts, mut id, mut focus, mut pressed, mut pos, mut serial) = (0, 15, 0, 6, (0, 0), 0);
    let point = |a: u32, b: u32| (a as i32 >> 8, b as i32 >> 8);
    loop {
        let e = w.event();
        let b = e.data;
        let old = if id == 15 { None } else { Some((opts, focus)) };
        let mut action = 6;
        let mut redraw = false;
        match (e.id, e.op) {
            (7, 0) => w.send(7, 3, &[b[0]]),
            (10, 0) => {
                w.send(10, 4, &[b[0]]);
                // Fixed-size panel. Acknowledge repeated configure events without rebuilding pixels.
                redraw = id == 15;
                if !redraw {
                    w.send(9, 6, &[]);
                }
            }
            (11, 1) => return 0,
            (12, 0) => {
                serial = b[0];
                pos = point(b[2], b[3]);
                w.send(14, 1, &[serial, 1])
            }
            (12, 1) => pressed = 6,
            (12, 2) => {
                let old = hit(pos);
                pos = point(b[1], b[2]);
                if old != hit(pos) {
                    w.send(14, 1, &[serial, if hit(pos) < 6 { 4 } else { 1 }]);
                }
            }
            (12, 3) if b[2] == 272 => {
                if b[3] != 0 {
                    pressed = hit(pos);
                    if pressed == 6 && pos.1 < 55 {
                        w.send(11, 5, &[6, b[0]])
                    }
                } else {
                    if pressed == hit(pos) {
                        action = pressed
                    }
                    pressed = 6
                }
            }
            (13, 3) if b[3] != 0 => match b[2] {
                1 => return 0,
                18 | 34 => {
                    let code = b[2];
                    drop(w);
                    unsafe {
                        let mut path = [0; 4096];
                        let home = libc::getenv(c"HOME".as_ptr());
                        if home.is_null() {
                            return 1;
                        }
                        let cmd = if code == 18 {
                            c"%s/.local/bin/nitroshot-edit"
                        } else {
                            c"%s/.local/bin/nitroshot-record"
                        };
                        let len = libc::snprintf(path.as_mut_ptr(), 4096, cmd.as_ptr(), home);
                        if !(1..4096).contains(&len) {
                            return 1;
                        }
                        libc::execv(path.as_ptr(), [path.as_ptr(), core::ptr::null()].as_ptr());
                        return 1;
                    }
                }
                28 | 57 => action = focus,
                15 | 108 | 103 => {
                    focus = (focus + if b[2] == 103 { 4 } else { 1 }) % 5;
                    redraw = true
                }
                _ => (),
            },
            _ => (),
        }
        match action {
            0..=2 => {
                drop(w);
                unsafe { launch([c"area", c"janela", c"tela"][action as usize], opts) }
            }
            3 | 4 => {
                focus = action;
                opts ^= 1 << (action - 3);
                redraw = true
            }
            5 => return 0,
            _ => (),
        }
        if redraw {
            draw(&mut w, id, opts, focus, old);
            id += 2
        }
    }
}
