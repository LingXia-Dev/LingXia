use super::{Error, Path, Result, SpeechText, models};
use tinyasr::{Event, Models, Session, Word};
use tokio::sync::{mpsc, oneshot};

type Request = (Vec<i16>, oneshot::Sender<SpeechText>);

fn append(text: &mut String, words: Vec<Word>) {
    for word in words {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

fn update(text: &mut SpeechText, events: Vec<Event>) {
    for event in events {
        match event {
            Event::Commit(words) => {
                append(&mut text.text, words);
                text.partial.clear();
            }
            Event::Replace(words) => {
                text.text.clear();
                append(&mut text.text, words);
                text.partial.clear();
            }
            Event::Partial { open, tail } => {
                text.partial.clear();
                append(&mut text.partial, open);
                append(&mut text.partial, tail);
            }
            Event::Eou { .. } => {}
        }
    }
}

pub(super) fn run(
    dir: &Path,
    pack: models::Pack,
    mut requests: mpsc::Receiver<Request>,
) -> Result<()> {
    let weights =
        Models::load_file(pack.path(dir), models::VAD.path(dir)).map_err(Error::invalid_data)?;
    let mut session =
        Session::new(&weights, pack.code, Default::default()).map_err(Error::invalid_arg)?;
    let mut text = SpeechText::default();
    let mut samples = Vec::with_capacity(1600);
    let mut count = 0;
    while let Some((packet, reply)) = requests.blocking_recv() {
        count += packet.len();
        if count > 16000 * 60 {
            return Err(Error::invalid_arg("recording exceeds one minute"));
        }
        if packet.is_empty() {
            update(&mut text, session.finish());
            text.done = true;
            let _ = reply.send(text);
            break;
        }
        samples.clear();
        samples.extend(packet.into_iter().map(|x| f32::from(x) / 32768.));
        update(&mut text, session.push(&samples));
        if reply
            .send(SpeechText {
                text: text.text.clone(),
                partial: text.partial.clone(),
                done: false,
            })
            .is_err()
        {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn word(s: &str, join: bool) -> Word {
        Word {
            text: s.into(),
            start: 0.,
            end: 0.,
            join,
        }
    }
    #[test]
    fn partial_replacement_and_word_spacing() {
        let mut t = SpeechText::default();
        update(
            &mut t,
            vec![
                Event::Partial {
                    open: vec![],
                    tail: vec![word("old", false)],
                },
                Event::Commit(vec![word("你", false), word("好", true)]),
                Event::Partial {
                    open: vec![word("one", false)],
                    tail: vec![word("two", false)],
                },
            ],
        );
        assert_eq!(t.text, "你好");
        assert_eq!(t.partial, "one two");
    }
}
