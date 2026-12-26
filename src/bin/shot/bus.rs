// Minimal little-endian D-Bus client for the KWin ScreenShot2 interface.
use super::{put, read};
use core::{ffi::CStr, mem};
use nitro::Fd;
struct Msg {
    b: [u8; 4096],
    n: usize,
}
impl Msg {
    fn add(&mut self, x: &[u8]) {
        self.b[self.n..self.n + x.len()].copy_from_slice(x);
        self.n += x.len()
    }
    fn align(&mut self, a: usize) {
        self.n = (self.n + a - 1) & !(a - 1)
    }
    fn num(&mut self, v: u32) {
        self.align(4);
        self.add(&v.to_le_bytes())
    }
    fn string(&mut self, s: &str) {
        self.num(s.len() as u32);
        self.add(s.as_bytes());
        self.add(&[0])
    }
    fn sig(&mut self, s: &str) {
        self.add(&[s.len() as u8]);
        self.add(s.as_bytes());
        self.add(&[0])
    }
    fn field(&mut self, k: u8, s: &str) {
        self.align(8);
        self.add(&[k, 1, if k == 1 { 111 } else { 115 }, 0]);
        self.string(s)
    }
    fn patch(&mut self, k: usize, n: usize) {
        self.b[k..k + 4].copy_from_slice(&(n as u32).to_le_bytes())
    }
    fn call(fd: i32, method: &str, geo: [i32; 4], pipe: i32) {
        let mut m = Self { b: [0; 4096], n: 0 };
        let hello = pipe < 0;
        m.add(&[108, 1, 0, 1]);
        m.num(0);
        m.num(if hello { 1 } else { 2 });
        m.num(0);
        if hello {
            m.field(1, "/org/freedesktop/DBus");
            m.field(2, "org.freedesktop.DBus");
            m.field(6, "org.freedesktop.DBus");
        } else {
            m.field(1, "/org/kde/KWin/ScreenShot2");
            m.field(2, "org.kde.KWin.ScreenShot2");
            m.field(6, "org.kde.KWin");
            m.align(8);
            m.add(&[9, 1, 117, 0]);
            m.num(1);
            m.align(8);
            m.add(&[8, 1, 103, 0]);
            m.sig(match method {
                "CaptureArea" => "iiuua{sv}h",
                "CaptureInteractive" => "ua{sv}h",
                _ => "a{sv}h",
            });
        }
        m.field(3, method);
        m.patch(12, m.n - 16);
        m.align(8);
        let start = m.n;
        if hello {
            put(fd, &m.b[..m.n]);
            return;
        }
        if method == "CaptureArea" {
            for x in geo {
                m.num(x as u32)
            }
        } else if method == "CaptureInteractive" {
            m.num(0)
        }
        let a = m.n;
        m.num(0);
        m.align(8);
        let k = m.n;
        m.string("include-decoration");
        m.sig("b");
        m.num(1);
        m.patch(a, m.n - k);
        m.num(0);
        m.patch(4, m.n - start);
        unsafe {
            let mut ctrl = [0usize; 3];
            let mut h: libc::msghdr = mem::zeroed();
            let mut io = libc::iovec {
                iov_base: m.b.as_mut_ptr().cast(),
                iov_len: m.n,
            };
            h.msg_iov = &mut io;
            h.msg_iovlen = 1;
            h.msg_control = ctrl.as_mut_ptr().cast();
            h.msg_controllen = 24;
            let p = libc::CMSG_FIRSTHDR(&h);
            (*p).cmsg_len = libc::CMSG_LEN(4) as _;
            (*p).cmsg_level = libc::SOL_SOCKET;
            (*p).cmsg_type = libc::SCM_RIGHTS;
            libc::CMSG_DATA(p).cast::<i32>().write(pipe);
            assert!(libc::sendmsg(fd, &h, 0) == m.n as isize)
        }
    }
}
fn word(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
fn reply(fd: i32, b: &mut [u8]) -> usize {
    loop {
        let mut h = [0; 16];
        read(fd, &mut h);
        assert!(h[0] == 108);
        let n = word(&h, 4);
        let hdr = (word(&h, 12) + 7) & !7;
        read(fd, &mut b[..hdr]);
        read(fd, &mut b[..n]);
        if h[1] == 2 {
            return n;
        }
        if h[1] == 3 {
            put(2, &b[..n]);
            panic!()
        }
    }
}
fn auth(fd: i32, data: &[u8], prefix: &[u8]) {
    put(fd, data);
    let mut buf = [0; 512];
    for i in 0..512 {
        read(fd, &mut buf[i..i + 1]);
        if buf[i] == 10 {
            assert!(buf.starts_with(prefix));
            return;
        }
    }
    panic!()
}
pub fn capture(method: &str, geo: [i32; 4]) -> (Fd, [u32; 4]) {
    unsafe {
        let address = libc::getenv(c"DBUS_SESSION_BUS_ADDRESS".as_ptr());
        let mut addr: libc::sockaddr_un = mem::zeroed();
        addr.sun_family = 1;
        if address.is_null() {
            libc::snprintf(
                addr.sun_path.as_mut_ptr(),
                108,
                c"/run/user/%u/bus".as_ptr(),
                libc::getuid(),
            );
        } else {
            let path = CStr::from_ptr(address)
                .to_bytes()
                .strip_prefix(b"unix:path=")
                .unwrap()
                .split(|v| *v == 44)
                .next()
                .unwrap();
            assert!(path.len() < 108);
            core::ptr::copy_nonoverlapping(
                path.as_ptr().cast(),
                addr.sun_path.as_mut_ptr(),
                path.len(),
            );
        }
        let bus = Fd(libc::socket(1, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0));
        let fd = bus.0;
        assert!(
            libc::connect(
                fd,
                (&addr as *const libc::sockaddr_un).cast(),
                mem::size_of_val(&addr) as _
            ) == 0
        );
        let mut uid = [0i8; 16];
        let n = libc::snprintf(uid.as_mut_ptr(), 16, c"%u".as_ptr(), libc::getuid()) as usize;
        let mut line = [0u8; 32];
        for i in 0..n {
            line[2 * i] = 51;
            line[2 * i + 1] = uid[i] as u8;
        }
        line[2 * n..2 * n + 2].copy_from_slice(b"\r\n");
        put(fd, b"\0AUTH EXTERNAL ");
        auth(fd, &line[..2 * n + 2], b"OK ");
        auth(fd, b"NEGOTIATE_UNIX_FD\r\n", b"AGREE_UNIX_FD");
        put(fd, b"BEGIN\r\n");
        let mut buf = [0u8; 8192];
        Msg::call(fd, "Hello", geo, -1);
        reply(fd, &mut buf);
        let mut p = [0; 2];
        assert!(
            libc::socketpair(1, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0, p.as_mut_ptr()) == 0
        );
        Msg::call(fd, method, geo, p[1]);
        libc::close(p[1]);
        let n = reply(fd, &mut buf);
        let mut dims = [0; 4];
        let mut i = 8;
        while i < n {
            let len = word(&buf, i);
            i += 4;
            let key = &buf[i..i + len];
            i += len + 1;
            let t = buf[i + 1];
            i += buf[i] as usize + 2;
            match t {
                117 | 105 | 98 => {
                    i = (i + 3) & !3;
                    for (j, name) in ["width", "height", "stride", "format"].iter().enumerate() {
                        if key == name.as_bytes() {
                            dims[j] = word(&buf, i) as u32
                        }
                    }
                    i += 4
                }
                115 | 111 => {
                    i = (i + 3) & !3;
                    i += 5 + word(&buf, i)
                }
                100 | 116 | 120 => i = ((i + 7) & !7) + 8,
                _ => panic!(),
            }
            i = (i + 7) & !7;
        }
        (Fd(p[0]), dims)
    }
}
