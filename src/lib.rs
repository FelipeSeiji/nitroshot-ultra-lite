#![no_std]
use core::ffi::CStr;
pub struct Wire(i32);
pub struct Fd(pub i32);
impl Drop for Fd {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}
pub struct Event {
    pub id: u32,
    pub op: u32,
    pub data: [u32; 128],
    pub fd: Option<Fd>,
}
impl Drop for Wire {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}
impl Wire {
    pub fn connect(names: &[&str]) -> Self {
        let mut w = unsafe {
            let name = libc::getenv(c"WAYLAND_DISPLAY".as_ptr());
            let dir = libc::getenv(c"XDG_RUNTIME_DIR".as_ptr());
            assert!(!name.is_null() && !dir.is_null());
            let mut addr: libc::sockaddr_un = core::mem::zeroed();
            addr.sun_family = libc::AF_UNIX as _;
            let mut n = 0;
            if *name != 47 {
                let d = CStr::from_ptr(dir).to_bytes();
                assert!(d.len() < 106);
                core::ptr::copy_nonoverlapping(dir, addr.sun_path.as_mut_ptr(), d.len());
                n = d.len();
                addr.sun_path[n] = 47;
                n += 1;
            }
            let l = libc::strlen(name);
            assert!(n + l < 108);
            core::ptr::copy_nonoverlapping(name, addr.sun_path.as_mut_ptr().add(n), l);
            let sock = libc::socket(1, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            assert!(
                libc::connect(
                    sock,
                    (&addr as *const libc::sockaddr_un).cast(),
                    core::mem::size_of_val(&addr) as _
                ) == 0
            );
            Self(sock)
        };
        w.send(1, 1, &[2]);
        w.send(1, 0, &[3]);
        let mut ids = [0; 8];
        loop {
            let e = w.event();
            if e.id == 3 {
                break;
            }
            if (e.id, e.op) == (2, 0) {
                let b =
                    unsafe { core::slice::from_raw_parts(e.data[2..].as_ptr().cast::<u8>(), 504) };
                for (j, s) in names.iter().enumerate() {
                    if ids[j] == 0
                        && e.data[1] as usize == s.len() + 1
                        && b.starts_with(s.as_bytes())
                    {
                        ids[j] = e.data[0]
                    }
                }
            }
        }
        for (j, s) in names.iter().enumerate() {
            assert!(ids[j] != 0 && s.len() < 60);
            let mut a = [0u32; 20];
            a[0] = ids[j];
            a[1] = s.len() as u32 + 1;
            unsafe {
                core::ptr::copy_nonoverlapping(s.as_ptr(), a[2..].as_mut_ptr().cast(), s.len());
            }
            let k = 3 + s.len() / 4;
            a[k] = 1;
            a[k + 1] = 4 + j as u32;
            w.send(2, 0, &a[..k + 2]);
        }
        w
    }
    pub fn send(&mut self, id: u32, op: u32, args: &[u32]) {
        self.message(id, op, args, None)
    }
    pub fn message(&mut self, id: u32, op: u32, args: &[u32], fd: Option<i32>) {
        let mut msg = [0u32; 64];
        msg[0] = id;
        msg[1] = op | (((args.len() + 2) as u32) << 18);
        msg[2..2 + args.len()].copy_from_slice(args);
        let b =
            unsafe { core::slice::from_raw_parts(msg.as_ptr().cast::<u8>(), (args.len() + 2) * 4) };
        if let Some(f) = fd {
            unsafe {
                let mut c = [0usize; 3];
                let mut h: libc::msghdr = core::mem::zeroed();
                let mut io = libc::iovec {
                    iov_base: b.as_ptr() as *mut _,
                    iov_len: b.len(),
                };
                h.msg_iov = &mut io;
                h.msg_iovlen = 1;
                h.msg_control = c.as_mut_ptr().cast();
                h.msg_controllen = 24;
                let p = libc::CMSG_FIRSTHDR(&h);
                (*p).cmsg_len = libc::CMSG_LEN(4) as _;
                (*p).cmsg_level = libc::SOL_SOCKET;
                (*p).cmsg_type = libc::SCM_RIGHTS;
                libc::CMSG_DATA(p).cast::<i32>().write(f);
                assert_eq!(libc::sendmsg(self.0, &h, 0), b.len() as isize);
            }
        } else {
            unsafe { assert!(libc::write(self.0, b.as_ptr().cast(), b.len()) == b.len() as isize) }
        }
    }
    pub fn event(&mut self) -> Event {
        unsafe {
            let mut head = [0u32; 2];
            let mut c = [0usize; 3];
            let mut h: libc::msghdr = core::mem::zeroed();
            let mut io = libc::iovec {
                iov_base: head.as_mut_ptr().cast(),
                iov_len: 8,
            };
            h.msg_iov = &mut io;
            h.msg_iovlen = 1;
            h.msg_control = c.as_mut_ptr().cast();
            h.msg_controllen = 24;
            assert_eq!(
                libc::recvmsg(self.0, &mut h, libc::MSG_WAITALL | libc::MSG_CMSG_CLOEXEC),
                8
            );
            let p = libc::CMSG_FIRSTHDR(&h);
            let fd = if !p.is_null() && (*p).cmsg_type == libc::SCM_RIGHTS {
                Some(Fd(libc::CMSG_DATA(p).cast::<i32>().read()))
            } else {
                None
            };
            let size = head[1] >> 16;
            assert!(size >= 8 && size % 4 == 0);
            let mut data = [0u32; 128];
            let n = (size - 8) as usize;
            assert!(n <= 512);
            if n > 0 {
                assert!(
                    libc::recv(self.0, data.as_mut_ptr().cast(), n, libc::MSG_WAITALL)
                        == n as isize
                );
            }
            assert!(head[0] != 1 || head[1] & 65535 != 0);
            Event {
                id: head[0],
                op: head[1] & 65535,
                data,
                fd,
            }
        }
    }
}
#[link(name = "c")]
extern "C" {}
impl Wire {
    pub fn batch(&self, words: &[u32]) {
        let mut bytes = unsafe {
            core::slice::from_raw_parts(words.as_ptr().cast::<u8>(), core::mem::size_of_val(words))
        };
        while !bytes.is_empty() {
            let n = unsafe { libc::write(self.0, bytes.as_ptr().cast(), bytes.len()) };
            assert!(n > 0);
            bytes = &bytes[n as usize..];
        }
    }
}
