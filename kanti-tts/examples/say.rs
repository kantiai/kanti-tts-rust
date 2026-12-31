use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let text = args.get(1).map(String::as_str).unwrap_or("Your coffee is ready.");
    let out = args.get(2).map(String::as_str).unwrap_or("kanti.wav");
    kanti_tts::wav_to_file(text, out).expect("synthesis failed");
    println!("Wrote {out} ({} Hz)", kanti_tts::SAMPLE_RATE);
}
