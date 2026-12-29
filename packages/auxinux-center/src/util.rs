//! Helpers d'execution de commandes externes.
//!
//! Le Center delegue tout le travail aux outils systeme deja presents:
//! `flatpak`, la CLI `auxi` (politique APT maison) et `apt-cache`. Les
//! operations privilegiees passent par `pkexec`, TOUJOURS sur un programme
//! installe a un emplacement fixe appartenant a root -- jamais sur un script
//! genere a la volee dans un repertoire temporaire.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;

/// ~/.config, ou XDG_CONFIG_HOME.
pub fn config_dir() -> PathBuf {
    xdg_home("XDG_CONFIG_HOME", ".config")
}

/// ~/.cache/auxinux-center: tout ce qui s'y trouve peut etre efface sans perte.
pub fn cache_dir() -> PathBuf {
    xdg_home("XDG_CACHE_HOME", ".cache").join("auxinux-center")
}

fn xdg_home(var: &str, default: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(default),
    }
}

pub struct Output {
    pub ok: bool,
    /// Code de sortie; `None` si le programme n'a pas pu etre lance ou a ete
    /// tue par un signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Execute une commande et capture sa sortie.
pub fn run(cmd: &str, args: &[&str]) -> Output {
    match Command::new(cmd).args(args).output() {
        Ok(o) => Output {
            ok: o.status.success(),
            code: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        },
        Err(e) => Output {
            ok: false,
            code: None,
            stdout: String::new(),
            stderr: format!("{cmd}: {e}"),
        },
    }
}

/// `run`, messages en anglais (LC_ALL=C.UTF-8, sans LANGUAGE): pour les sorties
/// dont on LIT les libelles. `apt-cache policy` ecrit « Installé : » et
/// « Candidat : » en session francaise: le centre n'y trouvait ni
/// « Installed: » ni « Candidate: », et ne voyait jamais de mise a jour
/// (audit du 2026-12-18).
pub fn run_c(cmd: &str, args: &[&str]) -> Output {
    match Command::new(cmd).args(args).env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE").output() {
        Ok(o) => Output {
            ok: o.status.success(),
            code: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        },
        Err(e) => Output { ok: false, code: None, stdout: String::new(), stderr: format!("{cmd}: {e}") },
    }
}

/// Lance un programme et le laisse vivre sa vie: ni attendu, ni lie a la
/// fenetre du centre.
pub fn spawn(cmd: &str, args: &[&str]) -> crate::model::ActionResult {
    match Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            // Attendu dans son coin: sans cela, chaque application lancee
            // restait en processus « defunct » jusqu'a la fermeture du centre.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            crate::model::ActionResult::ok("")
        }
        Err(e) => crate::model::ActionResult::err(format!("{cmd} : {e}")),
    }
}

/// Le programme est-il dans le PATH?
#[allow(dead_code)]
pub fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

/// pkexec lui-meme, par son chemin: un faux `pkexec` depose dans ~/.local/bin
/// afficherait sa propre fenetre de mot de passe.
pub const PKEXEC: &str = "/usr/bin/pkexec";

/// Chemin ABSOLU du programme a lancer en root.
///
/// pkexec resout un nom nu (« auxi », « mv ») avec le PATH de la SESSION, ou
/// Debian place ~/.local/bin et ~/bin en tete. N'importe quel programme lance
/// par la personne pouvait y deposer un faux `auxi`: la prochaine action du
/// centre le lancait en root, une fois le mot de passe tape (audit du
/// 2026-12-18). Un nom nu inconnu est REFUSE plutot que cherche.
pub fn root_program(name: &str) -> Option<&str> {
    if name.starts_with('/') {
        return Some(name);
    }
    match name {
        "auxi" => Some("/usr/bin/auxi"),
        "auxinux-profile" => Some("/usr/bin/auxinux-profile"),
        "flatpak" => Some("/usr/bin/flatpak"),
        _ => None,
    }
}

/// Les arguments de pkexec, programme en chemin absolu.
pub fn pkexec_args<'a>(args: &[&'a str]) -> Result<Vec<&'a str>, String> {
    let Some(first) = args.first() else {
        return Err(t!("pkexec: aucun programme", "pkexec: no program").into());
    };
    let Some(program) = root_program(first) else {
        return Err(tf!(
            "pkexec: programme sans chemin absolu refusé: {first}",
            "pkexec: program without an absolute path refused: {first}"
        ));
    };
    let mut full = vec![program];
    full.extend_from_slice(&args[1..]);
    Ok(full)
}

/// Execute une commande privilegiee via pkexec (declenche l'agent polkit).
/// `args[0]` est le programme a lancer en root, le reste ses arguments.
pub fn run_pkexec(args: &[&str]) -> Output {
    match pkexec_args(args) {
        Ok(full) => run(PKEXEC, &full),
        Err(e) => Output { ok: false, code: None, stdout: String::new(), stderr: e },
    }
}

/// Execute une commande en transmettant chaque ligne a `on_line` DES QU'ELLE
/// EST ECRITE, sortie standard et erreur melangees dans l'ordre d'arrivee.
///
/// `run()` n'attendait que la fin: une mise a jour de dix minutes restait muette
/// pendant dix minutes, puis ne rendait que la sortie d'erreur -- vide quand apt
/// s'arretait sur une question, qu'il pose sur la sortie standard.
///
/// Les retours chariot comptent comme des fins de ligne: c'est ainsi que
/// flatpak et wget redessinent leur ligne d'avancement.
pub fn run_streaming(cmd: &str, args: &[&str], on_line: &mut dyn FnMut(&str)) -> Output {
    run_streaming_input(cmd, args, None, on_line)
}

/// `run_streaming`, avec un texte donne sur l'entree standard (mot de passe
/// d'un nouveau compte: jamais sur la ligne de commande).
pub fn run_streaming_input(
    cmd: &str,
    args: &[&str],
    input: Option<&str>,
    on_line: &mut dyn FnMut(&str),
) -> Output {
    let spawned = Command::new(cmd)
        .args(args)
        // Personne ne peut repondre a une question: une entree fermee la fait
        // echouer tout de suite au lieu de bloquer l'operation indefiniment.
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            let message = format!("{cmd}: {e}");
            on_line(&message);
            return Output {
                ok: false,
                code: None,
                stdout: String::new(),
                stderr: message,
            };
        }
    };

    // Quelques octets: ils tiennent dans le tube, l'ecriture ne bloque pas
    // meme si le programme ne les lit qu'apres l'autorisation.
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }

    let (tx, rx) = mpsc::channel::<(bool, String)>();
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        readers.push(forward_lines(out, false, tx.clone()));
    }
    if let Some(err) = child.stderr.take() {
        readers.push(forward_lines(err, true, tx.clone()));
    }
    // Sans ce drop, le canal ne se fermerait jamais et la boucle attendrait
    // indefiniment apres la fin du programme.
    drop(tx);

    let mut stdout = String::new();
    let mut stderr = String::new();
    // La fin du PROGRAMME termine l'operation, pas la fermeture de ses tubes.
    // Un service lance par un script de paquet herite parfois de la sortie
    // standard et la garde ouverte: le centre attendait alors sans fin,
    // « operation en cours », apres une mise a jour pourtant terminee (audit
    // du 2026-12-18). Une fois le programme sorti, on laisse deux secondes
    // aux dernieres lignes, puis on conclut.
    let grace = std::time::Duration::from_secs(2);
    let mut exited_at: Option<std::time::Instant> = None;
    let mut drained = false;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok((is_err, line)) => {
                on_line(&line);
                let target = if is_err { &mut stderr } else { &mut stdout };
                target.push_str(&line);
                target.push('\n');
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                drained = true;
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if exited_at.is_none() && matches!(child.try_wait(), Ok(Some(_))) {
                    exited_at = Some(std::time::Instant::now());
                }
                if exited_at.is_some_and(|t| t.elapsed() >= grace) {
                    break;
                }
            }
        }
    }
    if drained {
        for reader in readers {
            let _ = reader.join();
        }
    }

    match child.wait() {
        Ok(status) => Output {
            ok: status.success(),
            code: status.code(),
            stdout,
            stderr,
        },
        Err(e) => Output {
            ok: false,
            code: None,
            stdout,
            stderr: format!("{stderr}{cmd}: {e}\n"),
        },
    }
}

/// Lit `source` jusqu'a sa fermeture et envoie chaque ligne non vide.
fn forward_lines<R: Read + Send + 'static>(
    mut source: R,
    is_err: bool,
    tx: mpsc::Sender<(bool, String)>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut pending: Vec<u8> = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = match source.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            for &byte in &buf[..n] {
                if byte == b'\n' || byte == b'\r' {
                    if !pending.is_empty() {
                        let line = String::from_utf8_lossy(&pending).into_owned();
                        pending.clear();
                        if tx.send((is_err, line)).is_err() {
                            return;
                        }
                    }
                } else {
                    pending.push(byte);
                }
            }
        }
        if !pending.is_empty() {
            let _ = tx.send((is_err, String::from_utf8_lossy(&pending).into_owned()));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_delivers_both_streams_and_exit_code() {
        let mut seen = Vec::new();
        let out = run_streaming(
            "sh",
            &["-c", "echo un; echo deux >&2; printf 'trois\\rquatre'; exit 3"],
            &mut |l| seen.push(l.to_string()),
        );
        assert!(!out.ok);
        assert_eq!(out.code, Some(3));
        seen.sort();
        assert_eq!(seen, vec!["deux", "quatre", "trois", "un"]);
        assert!(out.stderr.contains("deux"));
        assert!(out.stdout.contains("un"));
    }

    #[test]
    fn streaming_reports_a_missing_program() {
        let mut seen = Vec::new();
        let out = run_streaming("auxinux-programme-absent", &[], &mut |l| seen.push(l.to_string()));
        assert!(!out.ok);
        assert_eq!(out.code, None);
        assert_eq!(seen.len(), 1);
    }

    /// Un processus d'arriere-plan qui garde la sortie ouverte ne retient pas
    /// l'operation: avant, celle-ci attendait les 30 secondes du `sleep`.
    #[test]
    fn streaming_ends_with_the_program_not_with_its_pipes() {
        let start = std::time::Instant::now();
        let mut lines = Vec::new();
        let out = run_streaming("sh", &["-c", "sleep 30 & echo fini; exit 3"], &mut |l| lines.push(l.to_string()));
        assert!(start.elapsed() < std::time::Duration::from_secs(15), "attente de la fermeture du tube");
        assert_eq!(out.code, Some(3));
        assert_eq!(lines, vec!["fini"]);
    }

    #[test]
    fn streaming_does_not_wait_for_input() {
        // `read` sur une entree fermee rend immediatement: le test se
        // bloquerait si l'entree standard etait heritee d'un terminal.
        let out = run_streaming("sh", &["-c", "read x; echo fin"], &mut |_| {});
        assert!(out.stdout.contains("fin"));
    }
}
