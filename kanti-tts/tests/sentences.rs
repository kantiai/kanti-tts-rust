use std::fs;
use std::path::PathBuf;
use std::thread;

fn fnv1a_pcm(pcm: &[i16], mut sum: u32) -> u32 {
    for &s in pcm {
        let v = s as u16;
        sum = (sum ^ (v & 0xFF) as u32).wrapping_mul(16777619);
        sum = (sum ^ (v >> 8) as u32).wrapping_mul(16777619);
    }
    sum
}

fn fnv1a_bytes(buf: &[u8]) -> u32 {
    let mut sum: u32 = 2166136261;
    for &b in buf {
        sum = (sum ^ b as u32).wrapping_mul(16777619);
    }
    sum
}

#[test]
fn errors_and_early_abort() {
    assert_eq!(kanti_tts::SAMPLE_RATE, 24_000);
    assert_eq!(kanti_tts::DEFAULT_SEED, 0x5EED_1234);
    assert_eq!(kanti_tts::say("   \t\n"), Err(kanti_tts::Error::EmptyText));

    let mut calls = 0usize;
    let res = kanti_tts::stream("Hello, welcome to Kanti.", None, |_| {
        calls += 1;
        false
    });
    assert_eq!(res, Err(kanti_tts::Error::Aborted));
    assert_eq!(calls, 1);
}

#[test]
fn fifty_sentences_sample_for_sample() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let sent_raw = fs::read_to_string(root.join("test/sentences.txt")).expect("read sentences.txt");
    let exp_raw = fs::read_to_string(root.join("test/expected.txt")).expect("read expected.txt");

    let sentences: Vec<&str> = sent_raw.lines().collect();
    let expected: Vec<(usize, usize, u32)> = exp_raw
        .lines()
        .map(|l| {
            let mut it = l.split_whitespace();
            (
                it.next().unwrap().parse().unwrap(),
                it.next().unwrap().parse().unwrap(),
                it.next().unwrap().parse().unwrap(),
            )
        })
        .collect();

    assert_eq!(sentences.len(), 50);
    assert_eq!(expected.len(), 50);

    for (line, &(idx, exp_n, exp_h)) in sentences.iter().zip(expected.iter()) {
        // 1) say
        let pcm = kanti_tts::say(line).expect("say failed");
        assert_eq!(pcm.len(), exp_n, "say len mismatch at line {idx}");
        assert_eq!(fnv1a_pcm(&pcm, 2166136261), exp_h, "say hash mismatch at line {idx}");

        // 2) stream
        let mut sh = 2166136261u32;
        let sn = kanti_tts::stream(line, None, |chunk| {
            sh = fnv1a_pcm(chunk, sh);
            true
        })
        .expect("stream failed");
        assert_eq!(sn, exp_n, "stream len mismatch at line {idx}");
        assert_eq!(sh, exp_h, "stream hash mismatch at line {idx}");

        // 3) wav
        let wav = kanti_tts::wav(line).expect("wav failed");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + exp_n * 2);
        assert_eq!(fnv1a_bytes(&wav[44..]), exp_h, "wav hash mismatch at line {idx}");
    }

    // Concurrent thread-safety check
    let s1 = sentences[0].to_string();
    let s2 = sentences[1].to_string();
    let h1 = expected[0].2;
    let h2 = expected[1].2;
    let t1 = thread::spawn(move || fnv1a_pcm(&kanti_tts::say(&s1).unwrap(), 2166136261));
    let t2 = thread::spawn(move || fnv1a_pcm(&kanti_tts::say(&s2).unwrap(), 2166136261));
    assert_eq!(t1.join().unwrap(), h1);
    assert_eq!(t2.join().unwrap(), h2);
}
