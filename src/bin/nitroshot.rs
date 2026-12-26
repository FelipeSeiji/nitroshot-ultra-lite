#![no_std]
#![no_main]
#[path = "shot/bus.rs"]
mod bus;
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::CStr,
    ptr::null,
};
use miniz_oxide::deflate::core::*;
struct Heap;
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        libc::memalign(l.align().max(8), l.size()).cast()
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        libc::free(p.cast())
    }
}
#[global_allocator]
static HEAP: Heap = Heap;
#[panic_handler]
fn fail(_: &core::panic::PanicInfo) -> ! {
    unsafe { libc::_exit(1) }
}
fn put(fd: i32, mut b: &[u8]) {
    while !b.is_empty() {
        let n = unsafe { libc::write(fd, b.as_ptr().cast(), b.len()) };
        assert!(n > 0);
        b = &b[n as usize..]
    }
}
fn read(fd: i32, mut b: &mut [u8]) {
    while !b.is_empty() {
        let n = unsafe { libc::read(fd, b.as_mut_ptr().cast(), b.len()) };
        assert!(n > 0);
        b = &mut b[n as usize..]
    }
}
fn chunk(fd: i32, name: &[u8; 4], data: &[u8]) {
    let mut crc = crc32fast::Hasher::new();
    crc.update(name);
    crc.update(data);
    put(fd, &(data.len() as u32).to_be_bytes());
    put(fd, name);
    put(fd, data);
    put(fd, &crc.finalize().to_be_bytes())
}
fn png(fd: i32, input: i32, [w, h, stride, fmt]: [u32; 4]) {
    assert!(
        w > 0
            && w <= 65536
            && h > 0
            && h <= 65536
            && stride >= 4 * w
            && stride <= 1048576
            && (4..=6).contains(&fmt)
    );
    put(fd, b"\x89PNG\r\n\x1a\n");
    let mut head = [0; 13];
    head[..4].copy_from_slice(&w.to_be_bytes());
    head[4..8].copy_from_slice(&h.to_be_bytes());
    head[8] = 8;
    head[9] = 2;
    chunk(fd, b"IHDR", &head);
    let mut z = CompressorOxide::new(create_comp_flags_from_zip_params(1, 15, 0));
    let mut b = [0u8; 16385];
    for y in 0..h {
        let mut remaining = w as usize;
        let mut first = true;
        while remaining > 0 {
            let count = remaining.min(4096);
            let row = &mut b[1..1 + count * 4];
            read(input, row);
            for j in 0..count {
                let p = 4 * j;
                let rgb = [row[p + 2], row[p + 1], row[p]];
                row[3 * j..3 * j + 3].copy_from_slice(&rgb)
            }
            remaining -= count;
            let data = &b[(!first) as usize..1 + count * 3];
            first = false;
            let finish = remaining == 0 && y + 1 == h;
            let (status, used) = compress_to_output(
                &mut z,
                data,
                if finish {
                    TDEFLFlush::Finish
                } else {
                    TDEFLFlush::None
                },
                |out| {
                    chunk(fd, b"IDAT", out);
                    true
                },
            );
            assert!(
                used == data.len()
                    && status
                        == if finish {
                            TDEFLStatus::Done
                        } else {
                            TDEFLStatus::Okay
                        }
            );
        }
        let mut pad = (stride - w * 4) as usize;
        while pad > 0 {
            let n = pad.min(b.len() - 1);
            read(input, &mut b[1..1 + n]);
            pad -= n;
        }
    }
    chunk(fd, b"IEND", &[]);
}
unsafe fn launch(home: *const i8, rel: &CStr, params: &[*const i8]) -> ! {
    let mut path = [0; 4096];
    let n = libc::snprintf(
        path.as_mut_ptr(),
        4096,
        c"%s/.local/%s".as_ptr(),
        home,
        rel.as_ptr(),
    );
    assert!((1..4096).contains(&n));
    let mut args = [null(); 5];
    args[0] = path.as_ptr();
    args[1..1 + params.len()].copy_from_slice(params);
    libc::execv(args[0], args.as_ptr());
    libc::_exit(1)
}
unsafe fn pictures(home: *const i8, path: &mut [i8; 4096]) {
    let conf = libc::getenv(c"XDG_CONFIG_HOME".as_ptr());
    let mut data = [0u8; 8192];
    if conf.is_null() {
        libc::snprintf(
            path.as_mut_ptr(),
            4096,
            c"%s/.config/user-dirs.dirs".as_ptr(),
            home,
        );
    } else {
        libc::snprintf(path.as_mut_ptr(), 4096, c"%s/user-dirs.dirs".as_ptr(), conf);
    }
    let fd = libc::open(path.as_ptr(), 0);
    if fd >= 0 {
        libc::read(fd, data.as_mut_ptr().cast(), data.len());
        libc::close(fd);
    }
    let mut base = &b"$HOME/Imagens"[..];
    for l in data.split(|c| *c == 10) {
        if let Some(s) = l
            .strip_prefix(b"XDG_PICTURES_DIR=\"")
            .and_then(|s| s.strip_suffix(b"\""))
        {
            if s.starts_with(b"/") || s.starts_with(b"$HOME/") {
                base = s
            }
        }
    }
    let mut n = 0;
    if let Some(tail) = base.strip_prefix(b"$HOME") {
        base = tail;
        n = libc::strlen(home);
        assert!(n < 4000);
        core::ptr::copy_nonoverlapping(home, path.as_mut_ptr(), n);
    }
    assert!(n + base.len() < 4000);
    core::ptr::copy_nonoverlapping(base.as_ptr().cast(), path.as_mut_ptr().add(n), base.len());
    n += base.len();
    path[n] = 0;
    libc::mkdir(path.as_ptr(), 0o700);
    libc::strcat(path.as_mut_ptr(), c"/NitroShot".as_ptr());
    libc::mkdir(path.as_ptr(), 0o700);
}
#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *const *const i8) -> i32 {
    let home = libc::getenv(c"HOME".as_ptr());
    assert!(!home.is_null());
    if argc == 1 {
        launch(home, c"bin/nitroshot-painel", &[])
    }
    let arg = |i: usize| CStr::from_ptr(*argv.add(i)).to_str().unwrap();
    let action = if argc > 2 {
        *argv.add(2)
    } else {
        c"salvar".as_ptr()
    };
    let delay = if argc > 3 {
        *argv.add(3)
    } else {
        c"350".as_ptr()
    };
    let mut geo = [0; 4];
    let method = match arg(1) {
        "area" => {
            if argc < 5 {
                launch(home, c"lib/nitroshot/nitroselect", &[action, delay])
            }
            let mut fields = arg(4).split(',');
            for v in &mut geo {
                *v = fields.next().unwrap().parse().unwrap()
            }
            assert!(geo[2] > 0 && geo[3] > 0);
            "CaptureArea"
        }
        "janela" => "CaptureInteractive",
        "tela" => "CaptureWorkspace",
        _ => return 2,
    };
    libc::usleep(
        CStr::from_ptr(delay)
            .to_str()
            .unwrap()
            .parse::<u32>()
            .unwrap()
            .min(60000)
            * 1000,
    );
    let (socket, dims) = bus::capture(method, geo);
    let copy = CStr::from_ptr(action) == c"copiar";
    let mut path = [0i8; 4096];
    let out = if copy {
        let f = libc::open(home, libc::O_TMPFILE | 2, 0o600);
        if f < 0 {
            libc::memfd_create(c"Nitro".as_ptr(), 1)
        } else {
            f
        }
    } else {
        pictures(home, &mut path);
        let t = libc::time(core::ptr::null_mut());
        let mut stamp = [0; 64];
        libc::strftime(
            stamp.as_mut_ptr(),
            64,
            c"%Y%m%d-%H%M%S".as_ptr(),
            libc::localtime(&t),
        );
        let n = libc::strlen(path.as_ptr());
        libc::snprintf(
            path.as_mut_ptr().add(n),
            4096 - n,
            c"/NitroShot-%s-%d.png".as_ptr(),
            stamp.as_ptr(),
            libc::getpid(),
        );
        libc::open(
            path.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
            0o600,
        )
    };
    assert!(out >= 0);
    png(out, socket.0, dims);
    drop(socket);
    if copy {
        libc::fdatasync(out);
        libc::posix_fadvise(out, 0, 0, 4);
        assert!(libc::lseek(out, 0, 0) == 0 && libc::dup2(out, 0) == 0);
        if out != 0 {
            libc::close(out);
        }
        launch(home, c"lib/nitroshot/nitroclip", &[])
    }
    assert!(libc::close(out) == 0);
    libc::puts(path.as_ptr());
    0
}
