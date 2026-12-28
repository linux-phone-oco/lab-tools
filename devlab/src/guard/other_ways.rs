//! The other clients that reach a phone: telnet, netcat and socat to its telnet or ssh port, and adb by its
//! serial. Each is refused only where the door has a verb that does the same; what it has none for passes.

use super::{names, Met};

/// The ports a shell answers on: the door logs in there.
const SHELL_PORTS: [&str; 4] = ["22", "23", "ssh", "telnet"];

/// Why this program with these arguments is refused, if it is one of these; `serial` is adb's from the
/// environment (`ANDROID_SERIAL`).
pub fn refused(program: &str, args: &[String], serial: Option<&str>, met: &Met) -> Option<String> {
    match program {
        "telnet" => shell_port(program, args, &["-l", "-e", "-b", "-n", "-X", "-S"], met),
        "nc" | "ncat" | "netcat" => netcat(program, args, met),
        "socat" => socat(args, met),
        "adb" => adb(args, serial, met),
        _ => None,
    }
}

/// `program [options] HOST [PORT]` to a phone's shell: no port is the client's own default, telnet's 23.
fn shell_port(program: &str, args: &[String], valued: &[&str], met: &Met) -> Option<String> {
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        if valued.contains(&a.as_str()) {
            args.next();
        } else if !a.starts_with('-') {
            words.push(a.as_str());
        }
    }
    let (at, address) = words.iter().enumerate().find_map(|(i, w)| {
        let address = met.addresses.iter().find(|p| names(w, p))?;
        Some((i, address))
    })?;
    words
        .get(at + 1)
        .is_none_or(|port| SHELL_PORTS.contains(port))
        .then(|| through_the_door(program, &format!("the phone ({address})")))
}

/// netcat: `-z` only asks whether a port is open, `-l` listens - neither reaches a shell.
fn netcat(program: &str, args: &[String], met: &Met) -> Option<String> {
    let asks_or_listens = |a: &String| {
        a == "--listen"
            || a.strip_prefix('-')
                .is_some_and(|f| !f.starts_with('-') && f.contains(['z', 'l']))
    };
    if args.iter().any(asks_or_listens) {
        return None;
    }
    let valued = [
        "-w", "-p", "-s", "-i", "-I", "-O", "-q", "-x", "-X", "-P", "-T", "-V",
    ];
    shell_port(program, args, &valued, met)
}

fn socat(args: &[String], met: &Met) -> Option<String> {
    args.iter().find_map(|a| {
        let (kind, rest) = a.split_once(':')?;
        if !["tcp", "tcp4", "tcp-connect", "tcp4-connect"]
            .contains(&kind.to_ascii_lowercase().as_str())
        {
            return None;
        }
        let (host, port) = rest.split(',').next()?.split_once(':')?;
        (met.addresses.contains(host) && SHELL_PORTS.contains(&port))
            .then(|| through_the_door("socat", &format!("the phone ({host})")))
    })
}

/// adb to a lab phone: by its serial (`-s`, else `ANDROID_SERIAL`), or with no device named (or `-d`, the one on
/// USB) where a lab phone is reached by adb at all. Only the verbs the door has: a shell, a file put there, a
/// reboot.
fn adb<'a>(args: &'a [String], mut serial: Option<&'a str>, met: &Met) -> Option<String> {
    let mut args = args.iter().map(String::as_str);
    let verb = loop {
        let a = args.next()?;
        match a {
            "-s" => serial = args.next(),
            // an emulator, or a transport by its number: not known to be a lab phone
            "-e" | "-t" => return None,
            "-H" | "-P" | "-L" => {
                args.next();
            }
            _ if a.starts_with('-') || a.starts_with("wait-for-") => {}
            verb => break verb,
        }
    };
    let connection = match serial {
        Some(serial) => met.adb.get(serial)?,
        None => met.adb.values().next()?,
    };
    let on = match connection {
        Some(name) => format!(" --connection {name}"),
        None => String::new(),
    };
    let door = match verb {
        "shell" | "exec-out" => {
            format!("devlab phone sh{on} or devlab phone root{on} (commands on standard input)")
        }
        // the door feeds no data into a command: it puts the file there, and the command reads it
        "exec-in" => {
            format!("devlab phone put{on}, then devlab phone sh{on} or devlab phone root{on} on the file")
        }
        "push" => format!("devlab phone put{on}"),
        // into the bootloader or recovery the door has no verb
        "reboot" if args.next().is_none() => format!("devlab phone reboot{on}"),
        _ => return None,
    };
    Some(format!(
        "`adb {verb}` to a lab phone is refused: reach it through the door, which holds it for each change - \
         {door}, or the MCP door (devlab mcp)."
    ))
}

fn through_the_door(program: &str, to: &str) -> String {
    format!(
        "`{program}` to {to} is refused: reach it through the door, which holds it for each change - devlab phone \
         sh or devlab phone root (commands on standard input), devlab phone put, or the MCP door (devlab mcp)."
    )
}
