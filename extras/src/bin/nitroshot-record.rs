use gio::{
    glib::{
        self,
        variant::{Handle, ObjectPath},
        MainLoop, Variant,
    },
    prelude::*,
};
use gstreamer::{self as gst, prelude::*};
use std::{
    cell::RefCell,
    collections::HashMap,
    os::fd::{AsRawFd, OwnedFd},
    path::PathBuf,
    process::Command,
    rc::Rc,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Options = HashMap<String, Variant>;
const DEST: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";
fn token() -> String {
    format!("nitro{}", glib::uuid_string_random().replace('-', ""))
}
struct Session {
    bus: gio::DBusConnection,
    path: ObjectPath,
    fd: OwnedFd,
    node: u32,
}
fn portal() -> Result<Session> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let sender = bus.unique_name().ok_or("D-Bus indisponível")?[1..].replace('.', "_");
    // Subscribe before each method call so an immediate portal reply cannot be lost.
    let request = |name: &str, prefix: Vec<Variant>, mut opts: Options| -> Result<Options> {
        let key = token();
        let path = format!("{ROOT}/request/{sender}/{key}");
        opts.insert("handle_token".into(), key.to_variant());
        let args = Variant::tuple_from_iter(prefix.into_iter().chain([opts.to_variant()]));
        let answer = Rc::new(RefCell::new(None));
        let result = answer.clone();
        let sub = bus.subscribe_to_signal(
            Some(DEST),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            Some(&path),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| *result.borrow_mut() = Some(signal.parameters.clone()),
        );
        let reply = bus.call_sync(
            Some(DEST),
            ROOT,
            CAST,
            name,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            30000,
            gio::Cancellable::NONE,
        )?;
        if reply.child_value(0).str() != Some(&path) {
            return Err("Resposta inesperada do portal".into());
        }
        while answer.borrow().is_none() {
            glib::MainContext::default().iteration(true);
        }
        drop(sub);
        let (code, data) = answer
            .take()
            .unwrap()
            .get::<(u32, Options)>()
            .ok_or("Resposta inválida")?;
        if code != 0 {
            return Err("Seleção cancelada".into());
        }
        Ok(data)
    };
    let data = request(
        "CreateSession",
        vec![],
        Options::from([("session_handle_token".into(), token().to_variant())]),
    )?;
    let path = ObjectPath::try_from(
        data.get("session_handle")
            .and_then(Variant::str)
            .ok_or("Sessão ausente")?,
    )?;
    request(
        "SelectSources",
        vec![path.to_variant()],
        Options::from([
            ("types".into(), 3u32.to_variant()),
            ("multiple".into(), false.to_variant()),
        ]),
    )?;
    let data = request(
        "Start",
        vec![path.to_variant(), "".to_variant()],
        Options::new(),
    )?;
    let node = data
        .get("streams")
        .and_then(|s| s.get::<Vec<(u32, Options)>>())
        .and_then(|v| v.first().map(|p| p.0))
        .ok_or("Sem vídeo")?;
    let (reply, fds) = bus.call_with_unix_fd_list_sync(
        Some(DEST),
        ROOT,
        CAST,
        "OpenPipeWireRemote",
        Some(&(path.clone(), Options::new()).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        30000,
        gio::UnixFDList::NONE,
        gio::Cancellable::NONE,
    )?;
    let fd = fds
        .ok_or("PipeWire indisponível")?
        .get(reply.child_get::<Handle>(0).0)?;
    Ok(Session {
        bus,
        path,
        fd,
        node,
    })
}
fn run(test: bool) -> Result<()> {
    gst::init()?;
    let out = if test {
        PathBuf::from(std::env::args_os().nth(2).ok_or("Informe o arquivo WebM")?)
    } else {
        let dir = glib::user_special_dir(glib::UserDirectory::Videos)
            .unwrap_or_else(|| glib::home_dir().join("Videos"))
            .join("NitroShot");
        std::fs::create_dir_all(&dir)?;
        dir.join(
            glib::DateTime::now_local()?
                .format("NitroShot-%Y%m%d-%H%M%S.webm")?
                .as_str(),
        )
    };
    let session = if test {
        None
    } else {
        if gst::ElementFactory::find("pipewiresrc").is_none() {
            gst::Plugin::load_file(
                glib::home_dir().join(".local/lib/nitro-extras/libgstpipewire.so"),
            )?;
        }
        Some(portal()?)
    };
    let src = match &session {
        None => {
            "videotestsrc num-buffers=20 ! video/x-raw,width=320,height=240,framerate=10/1".into()
        }
        Some(s) => format!(
            "pipewiresrc fd={} path={} do-timestamp=true",
            s.fd.as_raw_fd(),
            s.node
        ),
    };
    let pipe=gst::parse::launch(&format!("{src} ! queue max-size-buffers=3 leaky=downstream ! videorate ! video/x-raw,framerate=15/1 ! videoconvert ! video/x-raw,format=I420 ! vp8enc deadline=1 cpu-used=8 threads=2 target-bitrate=2500000 ! webmmux ! fdsink name=save"))?.downcast::<gst::Pipeline>().map_err(|_|"Pipeline inválido")?;
    let file = tempfile::NamedTempFile::new_in(out.parent().unwrap())?;
    pipe.by_name("save")
        .ok_or("Sem saída")?
        .set_property("fd", file.as_raw_fd());
    let main = MainLoop::new(None, false);
    let done = main.clone();
    let error = Rc::new(RefCell::new(None));
    let status = error.clone();
    let _watch = pipe.bus().unwrap().add_watch_local(move |_, msg| {
        match msg.view() {
            gst::MessageView::Error(e) => *status.borrow_mut() = Some(e.error()),
            gst::MessageView::Eos(_) => (),
            _ => return glib::ControlFlow::Continue,
        }
        done.quit();
        glib::ControlFlow::Break
    })?;
    let stop = || {
        let p = pipe.clone();
        move || {
            p.send_event(gst::event::Eos::new());
        }
    };
    glib::unix_signal_add_local_once(libc::SIGINT, stop());
    let mut dialog = None;
    let _closed;
    if let Some(s) = &session {
        let end = stop();
        _closed = s.bus.subscribe_to_signal(
            Some(DEST),
            Some("org.freedesktop.portal.Session"),
            Some("Closed"),
            Some(&s.path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| end(),
        );
        let child = gio::Subprocess::newv(
            &[
                "kdialog".as_ref(),
                "--title".as_ref(),
                "NitroShot".as_ref(),
                "--ok-label".as_ref(),
                "Parar e salvar".as_ref(),
                "--msgbox".as_ref(),
                "Gravando a tela".as_ref(),
            ],
            gio::SubprocessFlags::NONE,
        )?;
        let end = stop();
        child.wait_async(gio::Cancellable::NONE, move |_| end());
        dialog = Some(child);
    }
    let started = pipe.set_state(gst::State::Playing);
    if started.is_ok() {
        main.run()
    }
    pipe.set_state(gst::State::Null)?;
    if let Some(child) = dialog {
        child.force_exit();
    }
    started?;
    if let Some(e) = error.take() {
        return Err(e.into());
    }
    if file.as_file().metadata()?.len() == 0 {
        return Err("Nenhum quadro recebido".into());
    }
    file.persist_noclobber(&out)?;
    println!("{}", out.display());
    Ok(())
}
fn main() {
    let test = std::env::args().nth(1).as_deref() == Some("--test");
    if let Err(e) = run(test) {
        eprintln!("{e}");
        if !test {
            let _ = Command::new("kdialog")
                .arg("--error")
                .arg(format!("Falha ao gravar: {e}"))
                .status();
        }
        std::process::exit(1)
    }
}
