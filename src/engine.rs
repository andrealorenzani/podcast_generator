// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The speech engine: a trait, and the implementation that talks to the Python worker
//! with one JSON object per line.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::audio::{Audio, read_wav};
use crate::error::{Result, failed, refused};
use crate::text::Language;

/// Model that invents a voice from a description.
pub const DESIGN_MODEL: &str = "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign";

/// Which voice to load.
#[derive(Debug, Clone, PartialEq)]
pub enum VoiceSpec {
    /// A fine-tuned checkpoint holding one speaker.
    Trained { model_dir: PathBuf, speaker: String },
    /// The base model imitating a reference clip.
    Cloned {
        model: String,
        reference: PathBuf,
        reference_text: String,
    },
    /// The design model following a description in words.
    Design { description: String },
}

impl VoiceSpec {
    /// The `load` message of the worker protocol.
    pub fn load_message(&self) -> Value {
        match self {
            VoiceSpec::Trained { model_dir, speaker } => json!({
                "cmd": "load", "kind": "trained", "model_dir": model_dir, "speaker": speaker,
            }),
            VoiceSpec::Cloned {
                model,
                reference,
                reference_text,
            } => json!({
                "cmd": "load", "kind": "cloned", "model": model,
                "reference": reference, "reference_text": reference_text,
            }),
            VoiceSpec::Design { description } => json!({
                "cmd": "load", "kind": "design", "model": DESIGN_MODEL,
                "description": description,
            }),
        }
    }
}

/// The emotional style of a line, with the clip that shows it when the voice has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Emotion {
    pub name: String,
    pub reference: Option<StyleReference>,
}

/// A clip, and what it says, that the base model imitates for one style.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleReference {
    pub audio: PathBuf,
    pub text: String,
    /// The base model that clones it.
    pub model: String,
}

/// One loaded voice.
pub trait TtsEngine {
    fn render(
        &mut self,
        text: &str,
        language: Language,
        seed: u64,
        emotion: Option<&Emotion>,
    ) -> Result<Audio>;
    /// Largest memory use so far, when the engine reports it.
    fn peak_memory_mb(&self) -> Option<u64>;
}

/// The speech recogniser of the laptop.
pub trait Transcriber {
    /// What is said in the WAV file `audio`.
    fn transcribe(&mut self, audio: &Path, language: Language) -> Result<String>;
}

/// Loads voices. Only one is kept alive at a time by the callers.
pub trait EngineFactory: Send + Sync {
    fn load(&self, voice: &VoiceSpec) -> Result<Box<dyn TtsEngine>>;
    fn transcriber(&self) -> Result<Box<dyn Transcriber>>;
}

/// The program that runs the worker.
#[derive(Debug, Clone)]
pub struct WorkerCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Starts a worker process for each voice.
pub struct ProcessFactory {
    command: WorkerCommand,
    /// Folder for the clips the worker writes before they are read back.
    scratch: PathBuf,
}

impl ProcessFactory {
    pub fn new(command: WorkerCommand, scratch: PathBuf) -> Self {
        ProcessFactory { command, scratch }
    }
}

impl ProcessFactory {
    fn start(&self) -> Result<ProcessEngine> {
        if !self.command.program.exists() {
            return Err(refused(
                "the speech software is not installed yet: open Settings and press Install",
            ));
        }
        std::fs::create_dir_all(&self.scratch)?;
        let mut child = Command::new(&self.command.program)
            .args(&self.command.args)
            .envs(self.command.env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| failed(format!("cannot start the speech engine: {e}")))?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(failed("cannot talk to the speech engine"));
        };
        Ok(ProcessEngine {
            child,
            input,
            output: BufReader::new(output),
            scratch: self.scratch.clone(),
            peak_memory_mb: None,
        })
    }
}

impl EngineFactory for ProcessFactory {
    fn load(&self, voice: &VoiceSpec) -> Result<Box<dyn TtsEngine>> {
        let mut engine = self.start()?;
        engine.call(&voice.load_message())?;
        Ok(Box::new(engine))
    }

    fn transcriber(&self) -> Result<Box<dyn Transcriber>> {
        Ok(Box::new(self.start()?))
    }
}

struct ProcessEngine {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    scratch: PathBuf,
    peak_memory_mb: Option<u64>,
}

impl ProcessEngine {
    /// Sends one request and waits for its answer.
    fn call(&mut self, request: &Value) -> Result<Value> {
        let stopped = || failed("the speech engine stopped unexpectedly (see the log)");
        writeln!(self.input, "{request}").map_err(|_| stopped())?;
        self.input.flush().map_err(|_| stopped())?;
        let mut line = String::new();
        loop {
            line.clear();
            if self.output.read_line(&mut line)? == 0 {
                return Err(stopped());
            }
            // Libraries may print to the same stream; answers are JSON objects.
            if line.trim_start().starts_with('{') {
                break;
            }
        }
        let answer: Value = serde_json::from_str(&line)?;
        if answer["ok"].as_bool() != Some(true) {
            let reason = answer["error"].as_str().unwrap_or("unknown error");
            return Err(failed(format!("the speech engine failed: {reason}")));
        }
        if let Some(memory) = answer["peak_memory_mb"].as_u64() {
            self.peak_memory_mb = Some(memory);
        }
        Ok(answer)
    }
}

impl TtsEngine for ProcessEngine {
    fn render(
        &mut self,
        text: &str,
        language: Language,
        seed: u64,
        emotion: Option<&Emotion>,
    ) -> Result<Audio> {
        let out = self.scratch.join(format!("{}.wav", Uuid::new_v4()));
        let mut request = json!({
            "cmd": "render", "text": text, "language": language.model_name(),
            "seed": seed, "out": out,
        });
        if let Some(emotion) = emotion {
            request["emotion"] = json!(emotion.name);
            if let Some(reference) = &emotion.reference {
                request["reference"] = json!(reference.audio);
                request["reference_text"] = json!(reference.text);
                request["reference_model"] = json!(reference.model);
            }
        }
        let result = self.call(&request).and_then(|_| read_wav(&out));
        let _ = std::fs::remove_file(&out);
        result
    }

    fn peak_memory_mb(&self) -> Option<u64> {
        self.peak_memory_mb
    }
}

impl Transcriber for ProcessEngine {
    fn transcribe(&mut self, audio: &Path, language: Language) -> Result<String> {
        let answer = self
            .call(&json!({"cmd": "transcribe", "audio": audio, "language": language.code()}))
            .map_err(|error| {
                let text = error.to_string();
                // An installation made before the recogniser was part of it.
                if text.contains("unknown command") || text.contains("ModuleNotFoundError") {
                    refused(
                        "the speech recogniser is not installed: open Settings and press Install",
                    )
                } else {
                    error
                }
            })?;
        answer["text"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| failed("the speech recogniser gave no text"))
    }
}

impl Drop for ProcessEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::testkit::tone;

    /// A worker written in shell: answers each request, copying a prepared clip.
    fn stub(dir: &std::path::Path, script: &str) -> ProcessFactory {
        let path = dir.join("worker.sh");
        std::fs::write(&path, script).unwrap();
        ProcessFactory::new(
            WorkerCommand {
                program: "/bin/sh".into(),
                args: vec![path.to_string_lossy().into_owned()],
                env: vec![("STUB_DIR".into(), dir.to_string_lossy().into_owned())],
            },
            dir.join("scratch"),
        )
    }

    const WORKER: &str = r#"
while read -r line; do
  echo "$line" >> "$STUB_DIR/requests.log"
  case "$line" in
    *'"cmd":"render"'*)
      out=$(printf '%s' "$line" | sed 's/.*"out":"\([^"]*\)".*/\1/')
      cp "$STUB_DIR/clip.wav" "$out" ;;
  esac
  echo "a library warning"
  echo '{"ok":true,"peak_memory_mb":1234}'
done
"#;

    // covers: REQ-005, REQ-064, REQ-065
    #[test]
    fn json_line_protocol_with_a_stub_worker() {
        let tmp = tempfile::tempdir().unwrap();
        crate::audio::write_wav(&tmp.path().join("clip.wav"), &tone(0.2, 0.5, 24_000), 16).unwrap();
        let factory = stub(tmp.path(), WORKER);
        let voice = VoiceSpec::Trained {
            model_dir: "/models/andrea".into(),
            speaker: "owner".into(),
        };
        let mut engine = factory.load(&voice).unwrap();
        let audio = engine.render("Ciao", Language::It, 7, None).unwrap();
        assert_eq!(audio.rate, 24_000);
        assert_eq!(engine.peak_memory_mb(), Some(1234));
        drop(engine);
        let design = VoiceSpec::Design {
            description: "calm".into(),
        };
        factory.load(&design).unwrap();
        let cloned = VoiceSpec::Cloned {
            model: "base".into(),
            reference: "/r.wav".into(),
            reference_text: "hello".into(),
        };
        factory.load(&cloned).unwrap();
        let log = std::fs::read_to_string(tmp.path().join("requests.log")).unwrap();
        for expected in [
            "\"kind\":\"trained\"",
            "\"language\":\"Italian\"",
            "\"seed\":7",
            DESIGN_MODEL,
            "\"reference_text\":\"hello\"",
        ] {
            assert!(log.contains(expected), "{expected}");
        }
    }

    // covers: REQ-100
    #[test]
    fn the_worker_transcribes_and_an_old_installation_says_what_to_do() {
        let tmp = tempfile::tempdir().unwrap();
        let hearing = stub(
            tmp.path(),
            "while read -r l; do echo \"$l\" > \"$STUB_DIR/heard.log\"; \
             echo '{\"ok\":true,\"text\":\"ciao a tutti\"}'; done",
        );
        let mut recogniser = hearing.transcriber().unwrap();
        let heard = recogniser
            .transcribe(Path::new("/a.wav"), Language::It)
            .unwrap();
        assert_eq!(heard, "ciao a tutti");
        let request = std::fs::read_to_string(tmp.path().join("heard.log")).unwrap();
        assert!(request.contains("\"cmd\":\"transcribe\"") && request.contains("\"it\""));
        let old = stub(
            tmp.path(),
            "read -r l; echo '{\"ok\":false,\"error\":\"unknown command: transcribe\"}'",
        );
        let error = old
            .transcriber()
            .unwrap()
            .transcribe(Path::new("/a.wav"), Language::It)
            .unwrap_err();
        assert!(error.to_string().contains("press Install"), "{error}");
    }

    #[test]
    fn worker_errors_and_crashes_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let voice = VoiceSpec::Design {
            description: "x".into(),
        };
        let refusing = stub(
            tmp.path(),
            "read -r l; echo '{\"ok\":false,\"error\":\"no model\"}'",
        );
        let error = refusing.load(&voice).err().unwrap();
        assert!(error.to_string().contains("no model"));
        let dying = stub(tmp.path(), "exit 0");
        assert!(dying.load(&voice).is_err());
        let missing = ProcessFactory::new(
            WorkerCommand {
                program: tmp.path().join("no-python"),
                args: vec![],
                env: vec![],
            },
            tmp.path().into(),
        );
        assert!(
            missing
                .load(&voice)
                .err()
                .unwrap()
                .to_string()
                .contains("Settings")
        );
    }
}
