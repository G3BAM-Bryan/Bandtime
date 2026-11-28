//! Privileged helper. Polkit runs this to step the system clock.
//!
//!     bandtime-setclock --offset -0.142
//!     bandtime-setclock --atomic-step 1.25 --disable-ntp --timezone Europe/London
//!     bandtime-setclock --ntp on
//!     bandtime-setclock --timezone Europe/London

fn main() {
    let mut args = std::env::args().skip(1);
    let mut offset: Option<f64> = None;
    let mut atomic: Option<f64> = None;
    let mut ntp: Option<bool> = None;
    let mut timezone: Option<String> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--offset" => offset = Some(number(&mut args, "--offset")),
            "--atomic-step" => atomic = Some(number(&mut args, "--atomic-step")),
            "--disable-ntp" => ntp = Some(false),
            "--ntp" => {
                let Some(raw) = args.next() else { fail("missing on or off after --ntp"); };
                ntp = Some(match raw.as_str() {
                    "on" | "true" => true,
                    "off" | "false" => false,
                    _ => fail("--ntp expects on or off"),
                });
            }
            "--timezone" => {
                let Some(raw) = args.next() else { fail("missing time zone"); };
                timezone = Some(raw);
            }
            "-h" | "--help" => {
                println!("Usage:");
                println!("  bandtime-setclock --offset SECONDS");
                println!("  bandtime-setclock --atomic-step SECONDS [--disable-ntp] [--timezone ZONE]");
                println!("  bandtime-setclock --ntp on|off");
                println!("  bandtime-setclock --timezone ZONE");
                return;
            }
            other => fail(&format!("unknown argument {other}")),
        }
    }
    if offset.is_none() && atomic.is_none() && ntp.is_none() && timezone.is_none() {
        fail("nothing to do");
    }
    if let Some(zone) = timezone.as_deref() {
        if let Err(err) = bandtime::clock::set_timezone(zone) {
            fail(&err);
        }
    }
    if let Some(on) = ntp {
        if let Err(err) = bandtime::clock::set_ntp(on) {
            fail(&err);
        }
    }
    if let Some(offset) = offset {
        if let Err(err) = bandtime::clock::apply_direct(offset, ntp != Some(true)) {
            fail(&err.to_string());
        }
        println!("ok {offset:+.6}");
    }
    if let Some(step) = atomic {
        if let Err(err) = bandtime::clock::adjust_realtime_large(step) {
            fail(&err.to_string());
        }
        println!("ok atomic {step:+.6}");
    }
}

fn number(args: &mut impl Iterator<Item = String>, flag: &str) -> f64 {
    let Some(raw) = args.next() else { fail(&format!("missing value for {flag}")); };
    match raw.parse::<f64>() {
        Ok(v) => v,
        Err(_) => fail(&format!("{flag} must be a number of seconds")),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}
