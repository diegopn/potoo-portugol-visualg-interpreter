use std::{
    fs,
    io::{Read, Write},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::sync_channel,
    },
    thread,
    time::Duration,
};

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

const CLI: &str = env!("CARGO_BIN_EXE_potoo-visualg");

fn run(source: &str, input: &str) -> Output {
    let unique = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    let path = std::env::temp_dir().join(format!("potoo-visualg-{process}-{unique}.alg"));
    fs::write(&path, source).unwrap();

    let mut child = Command::new(CLI)
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    fs::remove_file(path).unwrap();
    output
}

#[test]
fn runs_a_simple_source_file() {
    let output = run(
        "algoritmo \"exemplo\"\ninicio\n  escreval(\"Olá, VisuAlg!\")\nfimalgoritmo\n",
        "",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "Olá, VisuAlg!\n");
}

#[test]
fn routes_terminal_input_and_output() {
    let output = run(
        "algoritmo \"exemplo\"\nvar\n  valor: inteiro\ninicio\n  leia(valor)\n  escreval(valor)\nfimalgoritmo\n",
        "7\n",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("7"));
}

#[test]
fn flushes_program_output_before_waiting_for_input() {
    let unique = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    let path = std::env::temp_dir().join(format!("potoo-visualg-{process}-{unique}.alg"));
    fs::write(
        &path,
        "algoritmo \"prompt\"\nvar\n  valor: inteiro\ninicio\n  escreval(\"PRONTO\")\n  leia(valor)\n  escreval(\"FIM\")\nfimalgoritmo\n",
    )
    .unwrap();

    let mut child = Command::new(CLI)
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (ready_sender, ready_receiver) = sync_channel(1);
    let output_reader = thread::spawn(move || {
        let mut stdout = stdout;
        let mut first = vec![0; b"PRONTO\n".len()];
        stdout.read_exact(&mut first).unwrap();
        ready_sender.send(first).unwrap();
        let mut remaining = Vec::new();
        stdout.read_to_end(&mut remaining).unwrap();
        remaining
    });

    let first_output = match ready_receiver.recv_timeout(Duration::from_secs(3)) {
        Ok(output) => output,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait_with_output();
            let _ = output_reader.join();
            let _ = fs::remove_file(path);
            panic!("program output was not flushed before input: {error}");
        }
    };
    child.stdin.take().unwrap().write_all(b"7\n").unwrap();
    let output = child.wait_with_output().unwrap();
    let remaining_output = output_reader.join().unwrap();
    fs::remove_file(path).unwrap();

    assert_eq!(first_output, b"PRONTO\n");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(remaining_output, b"FIM\n");
}

#[test]
fn reports_source_diagnostics_with_a_failure_status() {
    let output = run("@", "");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("1:1"));
}
