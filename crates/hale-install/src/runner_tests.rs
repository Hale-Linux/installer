use super::*;
use crate::out::Memory;

fn system() -> (System, Memory) {
    let memory = Memory::default();
    let system = System { log: Log::to_writer(memory.clone()), cancel: Cancel::default() };
    (system, memory)
}

fn shell(script: &str) -> Cmd {
    Cmd::act("sh").args(["-c", script])
}

#[test]
fn a_command_reads_like_in_a_shell() {
    let cmd = Cmd::act("mkfs.ext4")
        .args(["-L", "hale boot", "", "it's", "a;b", "UUID=1", "$x"])
        .env("LC_ALL", "C");
    assert_eq!(
        cmd.to_string(),
        r"LC_ALL=C mkfs.ext4 -L 'hale boot' '' 'it'\''s' 'a;b' UUID=1 '$x'"
    );
}

#[test]
fn looking_keeps_the_whole_answer_and_errors_apart() {
    let (mut system, log) = system();
    let cmd = Cmd::look("sh").args(["-c", "printf 'a\\n\\nb'; echo warning >&2"]);
    assert_eq!(system.call(&cmd).unwrap().text, "a\n\nb");
    assert!(log.text().contains("  warning"));
    assert!(!log.text().contains("a\n\nb"));
}

#[test]
fn a_failure_brings_the_last_lines() {
    let (mut system, log) = system();
    let error = system.call(&shell("echo out; echo why >&2; exit 3")).unwrap_err();
    let RunError::Failed(answer) = &error else { panic!("{error}") };
    assert_eq!(answer.code, 3);
    assert!(answer.text.contains("why") && answer.text.contains("out"));
    assert!(log.text().contains("ended with 3"));
    assert!(matches!(system.call(&Cmd::act("/no/such/program")), Err(RunError::Missing(_))));
}

#[test]
fn lines_arrive_one_by_one_also_from_a_progress_display() {
    let (mut system, _) = system();
    let mut lines = Vec::new();
    let result = system.run(&shell(r"printf 'one\rtwo\r\n\nthree'"), &mut |event| {
        if let Event::Line(line) = event {
            lines.push(line.to_owned());
        }
        Flow::On
    });
    assert_eq!(result.unwrap().code, 0);
    assert_eq!(lines, ["one", "two", "three"]);
}

#[test]
fn scripts_are_logged_and_secrets_are_not() {
    let (mut system, log) = system();
    let copy = Cmd::look("cat");
    assert_eq!(
        system.call(&copy.clone().script("label: gpt\n".into())).unwrap().text,
        "label: gpt\n"
    );
    assert!(log.text().contains("  < label: gpt"));
    let secret = Secret::new("çok gizli");
    assert_eq!(system.call(&copy.secret(&secret)).unwrap().text, "çok gizli");
    assert!(!log.text().contains("gizli"));
}

#[test]
fn programs_get_a_clean_environment() {
    let (mut system, _) = system();
    let env = Cmd::look("env").env("CONTAINERS_REGISTRIES_CONF", "/x");
    let text = system.call(&env).unwrap().text;
    for line in ["LC_ALL=C.UTF-8", "HOME=/root", "CONTAINERS_REGISTRIES_CONF=/x"] {
        assert!(text.lines().any(|l| l == line), "{line} is not in {text}");
    }
    assert!(!text.contains("CARGO"), "{text}");
}

#[test]
fn stopping_ends_long_work_and_all_it_started() {
    let (mut system, _) = system();
    let begin = Instant::now();
    let mut child = 0;
    let cancel = system.cancel.clone();
    let result = system.run(&shell("sleep 60 & echo $!; wait").long(), &mut |event| {
        if let Event::Line(line) = event {
            child = line.parse().unwrap();
            cancel.set();
        }
        Flow::On
    });
    assert!(matches!(result, Err(RunError::Cancelled)));
    assert!(begin.elapsed() < Duration::from_secs(5));
    // Ended, and nobody but the system has to know about it any more.
    let state = std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
    assert!(state.is_empty() || state.contains(") Z "), "{state}");
    // Nothing long is started any more, short work still is.
    assert!(matches!(system.call(&shell("true").long()), Err(RunError::Cancelled)));
    assert!(system.call(&shell("true")).is_ok());
}

#[test]
fn short_work_is_left_to_finish() {
    let (mut system, _) = system();
    let cancel = system.cancel.clone();
    let result = system.run(&shell("echo begin; sleep 1; echo end"), &mut |_| {
        cancel.set();
        Flow::On
    });
    assert!(result.unwrap().text.ends_with("end"));
}

#[test]
fn whoever_watches_can_stop_it() {
    let (mut system, _) = system();
    let begin = Instant::now();
    let result = system.run(&shell("sleep 60"), &mut |event| match event {
        Event::Tick(id) if id > 0 => Flow::Stop,
        _ => Flow::On,
    });
    assert!(matches!(result, Err(RunError::Stopped)));
    assert!(begin.elapsed() < Duration::from_secs(5));
}

#[test]
fn what_never_ends_is_ended() {
    let (mut system, log) = system();
    let begin = Instant::now();
    let result = system.call(&shell("sleep 60").within(Duration::from_millis(200)));
    assert!(matches!(result, Err(RunError::Stopped)));
    assert!(begin.elapsed() < Duration::from_secs(5));
    assert!(log.text().contains("does not come to an end"));
    assert!(system.call(&shell("true").within(Duration::from_secs(9))).is_ok());
}

#[test]
fn something_left_behind_does_not_hold_us_up() {
    let (mut system, _) = system();
    let begin = Instant::now();
    assert!(system.call(&shell("sleep 30 & echo done")).is_ok());
    assert!(begin.elapsed() < Duration::from_secs(10));
}
