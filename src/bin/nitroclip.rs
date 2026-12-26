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
fn run(_: i32, _: *const *const i8) {
    let mut w = Wire::connect(&["wl_seat", "zwlr_data_control_manager_v1"]);
    w.send(5, 0, &[6]);
    w.send(5, 1, &[7, 4]);
    w.send(
        6,
        0,
        &[
            10,
            u32::from_le_bytes(*b"imag"),
            u32::from_le_bytes(*b"e/pn"),
            103,
        ],
    );
    w.send(7, 0, &[6]);
    unsafe {
        libc::signal(libc::SIGCHLD, libc::SIG_IGN);
    }
    loop {
        let e = w.event();
        match (e.id, e.op) {
            (6, 1) | (7, 2) => break,
            (6, 0) => {
                if let Some(fd) = e.fd {
                    unsafe {
                        if libc::fork() == 0 {
                            libc::alarm(30);
                            let mut off = 0;
                            while libc::sendfile(fd.0, 0, &mut off, 1 << 20) > 0 {}
                            libc::posix_fadvise(0, 0, 0, libc::POSIX_FADV_DONTNEED);
                            libc::_exit(0)
                        }
                    }
                }
            }
            _ => (),
        }
    }
}
