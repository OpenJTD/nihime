use libakaza::{
    config::EngineConfig,
    engine::{base::HenkanEngine, bigram_word_viterbi_engine::BigramWordViterbiEngineBuilder},
};
use std::{io::BufRead, time::Instant};
fn main() -> anyhow::Result<()> {
    let t = Instant::now();
    let e = BigramWordViterbiEngineBuilder::new(EngineConfig {
        dicts: vec![libakaza::config::DictConfig {
            path: "SKK-JISYO.L".into(),
            encoding: libakaza::config::DictEncoding::EucJp,
            ..Default::default()
        }],
        dict_cache: false,
        model: "akaza-default-model".into(),
        reranking_weights: Default::default(),
        convert_k: 10,
    })
    .build()?;
    eprintln!("load_ms {}", t.elapsed().as_millis());
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let y = line.split('|').next().unwrap();
        for i in 0..6 {
            let start = Instant::now();
            let paths = e.convert_k_best(y, None, 10)?;
            let mut list = Vec::new();
            for p in &paths {
                let x: String = p.segments.iter().map(|s| s[0].surface.as_str()).collect();
                if !list.contains(&x) {
                    list.push(x)
                }
            }
            let count = list.len();
            let mut pool: Vec<String> = list.iter().take(3).cloned().collect();
            for (j, seg) in paths[0].segments.iter().enumerate() {
                for alt in seg.iter().skip(1).take(12) {
                    if alt.yomi != seg[0].yomi {
                        continue;
                    }
                    let x: String = paths[0]
                        .segments
                        .iter()
                        .enumerate()
                        .map(|(k, s)| {
                            if k == j {
                                alt.surface.as_str()
                            } else {
                                s[0].surface.as_str()
                            }
                        })
                        .collect();
                    if !pool.contains(&x) && pool.len() < 10 {
                        pool.push(x)
                    }
                }
            }
            let n = start.elapsed().as_micros();
            if i > 0 {
                println!(
                    "{}\t{}\t{}",
                    y,
                    n,
                    format!("{}\t{}\t{}", count, list.join("|"), pool.join("\t"))
                );
            }
        }
    }
    Ok(())
}
