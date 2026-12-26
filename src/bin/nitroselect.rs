#![no_std]
#![no_main]
use nitro::Wire;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { libc::_exit(1) }
}
#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const i8) -> i32 {
    run(argc, argv);
    0
}
fn paint(w: &mut Wire, (x, y): (u32, u32), (a, b): (u32, u32), first: bool) {
    let (l, t, r, d) = (x.min(a), y.min(b), x.max(a), y.max(b));
    // Batch the four subsurfaces and parent commit into one Wayland write.
    let mut frame = [0u32; 96];
    let mut n = 0;
    let mut append = |words: &[u32]| {
        frame[n..n + words.len()].copy_from_slice(words);
        n += words.len();
    };
    for (s, p, q, width, height) in [
        (21, l, t, r - l + 1, 2),
        (24, l, d, r - l + 1, 2),
        (27, l, t, 2, d - t + 1),
        (30, r, t, 2, d - t + 1),
    ] {
        append(&[
            s + 1,
            (16 << 16) | 1,
            p,
            q,
            s + 2,
            (16 << 16) | 2,
            width,
            height,
        ]);
        if first {
            append(&[s, (20 << 16) | 1, 19, 0, 0, s, (24 << 16) | 2, 0, 0, 1, 1]);
        }
        append(&[s, (8 << 16) | 6]);
    }
    append(&[11, (8 << 16) | 6]);
    w.batch(&frame[..n]);
}
fn run(argc: i32, argv: *const *const i8) {
    assert!(argc == 3);
    let mut w = Wire::connect(&[
        "wl_compositor",
        "wl_seat",
        "wl_shm",
        "wl_subcompositor",
        "wp_viewporter",
        "zwlr_layer_shell_v1",
        "wp_cursor_shape_manager_v1",
    ]);
    w.send(4, 0, &[11]);
    w.send(9, 0, &[12, 11, 0, 3, 6, 0x7274694e, 0x6f]);
    w.send(8, 1, &[13, 11]);
    w.send(5, 0, &[14]);
    w.send(5, 1, &[15]);
    w.send(10, 1, &[16, 14]);
    unsafe {
        let fd = libc::memfd_create(c"Nitro".as_ptr(), 1);
        let pixels = [16u8, 11, 7, 16, 191, 227, 97, 255];
        assert!(libc::write(fd, pixels.as_ptr().cast(), 8) == 8);
        w.message(6, 0, &[17, 8], Some(fd));
        libc::close(fd);
    }
    for i in 0..2 {
        w.send(17, 0, &[18 + i, i * 4, 1, 1, 4, 0])
    }
    w.send(4, 1, &[20]);
    for s in [21, 24, 27, 30] {
        w.send(4, 0, &[s]);
        w.send(7, 1, &[s + 1, s, 11]);
        w.send(8, 1, &[s + 2, s]);
        w.send(s, 5, &[20])
    }
    w.send(12, 0, &[0, 0]);
    w.send(12, 1, &[15]);
    w.send(12, 2, &[u32::MAX]);
    w.send(12, 4, &[1]);
    w.send(11, 6, &[]);
    let (mut width, mut height) = (1, 1);
    let mut pos = (0, 0);
    let mut start = None;
    let mut first = true;
    loop {
        let e = w.event();
        let b = e.data;
        let point = |x: u32, y: u32| {
            (
                ((x as i32).max(0) as u32 / 256).min(width - 1),
                ((y as i32).max(0) as u32 / 256).min(height - 1),
            )
        };
        match (e.id, e.op) {
            (12, 0) => {
                width = b[1];
                height = b[2];
                assert!(width > 0 && height > 0);
                w.send(12, 6, &[b[0]]);
                w.send(13, 2, &[width, height]);
                w.send(11, 1, &[18, 0, 0]);
                w.send(11, 2, &[0, 0, width, height]);
                w.send(11, 6, &[]);
                #[cfg(feature = "bench")]
                {
                    unsafe {
                        libc::sleep(2);
                    }
                    for j in 0..180 {
                        paint(
                            &mut w,
                            (15, 15),
                            (20 + j * (width - 40) / 180, 20 + j * (height - 40) / 180),
                            j == 0,
                        );
                        unsafe {
                            libc::usleep(16667);
                        }
                    }
                    return;
                }
            }
            (12, 1) => return,
            (15, 3) if b[2] == 1 && b[3] != 0 => return,
            (14, 0) => {
                pos = point(b[2], b[3]);
                w.send(16, 1, &[b[0], 8])
            }
            (14, 2) => {
                pos = point(b[1], b[2]);
                if let Some(p) = start {
                    paint(&mut w, p, pos, first);
                    first = false
                }
            }
            (14, 3) if b[2] == 273 => return,
            (14, 3) if b[2] == 272 => {
                if b[3] != 0 {
                    start = Some(pos)
                } else if let Some((x, y)) = start.take() {
                    let (a, d) = pos;
                    if x != a && y != d {
                        drop(w);
                        unsafe {
                            let home = libc::getenv(c"HOME".as_ptr());
                            assert!(!home.is_null());
                            let n = libc::strlen(home);
                            let tail = b"/.local/bin/nitroshot\0";
                            let mut path = [0i8; 4096];
                            assert!(n + tail.len() <= 4096);
                            core::ptr::copy_nonoverlapping(home, path.as_mut_ptr(), n);
                            core::ptr::copy_nonoverlapping(
                                tail.as_ptr().cast(),
                                path.as_mut_ptr().add(n),
                                tail.len(),
                            );
                            let mut geo = [0u8; 48];
                            let mut end = 0;
                            for mut v in [x.min(a), y.min(d), x.abs_diff(a), y.abs_diff(d)] {
                                let begin = end;
                                loop {
                                    geo[end] = 48 + (v % 10) as u8;
                                    end += 1;
                                    v /= 10;
                                    if v == 0 {
                                        break;
                                    }
                                }
                                geo[begin..end].reverse();
                                geo[end] = 44;
                                end += 1;
                            }
                            geo[end - 1] = 0;
                            let args = [
                                path.as_ptr(),
                                c"area".as_ptr(),
                                *argv.add(1),
                                *argv.add(2),
                                geo.as_ptr().cast(),
                                core::ptr::null(),
                            ];
                            libc::execv(path.as_ptr(), args.as_ptr());
                            libc::_exit(1);
                        }
                    }
                }
            }
            _ => (),
        }
    }
}
