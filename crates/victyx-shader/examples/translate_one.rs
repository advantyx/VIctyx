//! Translates one console program saved by `VICTYX_SHADER_SAVE` (`<hash>.<stage>.cdxil`)
//! and writes the host DXIL container: `translate_one <in.cdxil> <out.dxil> [--console]`.
//! For comparing a translation's ISA (RGA) before and after a change to the translator.
//! `--console`: also print the console program's own instruction counts by name.

use victyx_shader::{Container, FourCC, HwStage};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: translate_one <in.cdxil> <out.dxil> [--console]");
        std::process::exit(2);
    }
    let (input, output) = (&args[1], &args[2]);
    let container = std::fs::read(input).expect("read the saved program");
    if args.iter().any(|a| a == "--console") {
        console_counts(&container);
    }
    match victyx_shader::emit::translate(&container) {
        Ok(shader) => {
            std::fs::write(output, &shader.dxil).expect("write the DXIL");
            println!("{} bytes of DXIL", shader.dxil.len());
        }
        Err(e) => {
            eprintln!("not translated: {e}");
            std::process::exit(1);
        }
    }
}

/// The console program's instructions, by name, heaviest first.
fn console_counts(container: &[u8]) {
    let Ok(c) = Container::parse(container) else {
        eprintln!("console: not a container");
        return;
    };
    let Some(dxil) = c.part(FourCC::DXIL) else {
        eprintln!("console: no DXIL part");
        return;
    };
    let Ok(programs) = victyx_shader::native_programs(dxil.data) else {
        eprintln!("console: no native programs");
        return;
    };
    let Some(p) = programs.iter().find(|p| matches!(p.stage, HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms)) else {
        eprintln!("console: no vertex, pixel, compute or mesh program");
        return;
    };
    let Ok(insts) = victyx_shader::gfx10::decode(&p.code) else {
        eprintln!("console: the code does not decode");
        return;
    };
    let mut by: std::collections::BTreeMap<&'static str, usize> = Default::default();
    for i in &insts {
        *by.entry(i.name().unwrap_or("?")).or_default() += 1;
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by(|a, b| b.1.cmp(&a.1));
    println!("console: {} instructions, {} bytes of code", insts.len(), p.code.len());
    for (name, n) in by.iter().take(30) {
        println!("  {n:6} {name}");
    }
}
