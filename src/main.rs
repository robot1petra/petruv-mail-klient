#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use petr_mail::{language::Language, options::Options, ui::Client};
    use std::process::ExitCode;

    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--convert-isolated"] {
        return ExitCode::from(petr_mail::isolated::worker());
    }
    if args == ["--probe-reader"] {
        std::process::exit(petr_mail::isolated::probe())
    }
    let system = Language::system();
    if matches!(
        args.first().map(String::as_str),
        Some("--minilm" | "--minilm-pipe")
    ) {
        let Some(lang) = Language::resolve(&args[1..], system) else {
            return ExitCode::from(2);
        };
        return ExitCode::from(u8::from(!petr_mail::ui::minilm::show(
            lang,
            args[0] == "--minilm-pipe",
        )));
    }
    let args = if args.first().is_some_and(|s| s == "--a0-reader") {
        if !petr_mail::ui::minilm::connect() {
            return ExitCode::from(2);
        }
        &args[1..]
    } else {
        args.as_slice()
    };
    let Some(options) = Options::parse(args, system) else {
        alert(system.pick(
            "Použijte --lang cs, --lang en nebo --lang auto. Pro test bez sítě zadejte --self-test.",
            "Use --lang cs, --lang en or --lang auto. Use --self-test for synthetic data.",
        ));
        return ExitCode::from(2);
    };
    let lang = options.lang;
    match windows_reactor::App::run_component::<Client>(options) {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => {
            alert(lang.pick(
                "Aplikaci nelze spustit. Zkontrolujte Windows App Runtime 2.6.4 x64.",
                "Cannot start the app. Check Windows App Runtime 2.6.4 x64.",
            ));
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn alert(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    // SAFETY: null parent, two valid null-terminated strings for this synchronous call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::w!("Petr Mail"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("Windows 11 x64 required.");
    std::process::ExitCode::FAILURE
}
