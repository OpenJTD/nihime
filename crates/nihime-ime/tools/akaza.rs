// Built as an example of the pinned libakaza checkout by prepare-ime.sh.
use libakaza::{
    config::{DictConfig, DictEncoding, EngineConfig},
    engine::{base::HenkanEngine, bigram_word_viterbi_engine::BigramWordViterbiEngineBuilder},
};
use std::io::{self, BufRead, Write};

fn main() -> anyhow::Result<()> {
    let engine = BigramWordViterbiEngineBuilder::new(EngineConfig {
        dicts: vec![DictConfig {
            path: "SKK-JISYO.L".into(),
            encoding: DictEncoding::EucJp,
            ..Default::default()
        }],
        dict_cache: false,
        model: "akaza-default-model".into(),
        reranking_weights: Default::default(),
        convert_k: 10,
    })
    .build()?;
    for line in io::stdin().lock().lines() {
        let reading = line?;
        anyhow::ensure!(!reading.is_empty() && reading.len() <= 384);
        let paths = engine.convert_k_best(&reading, None, 10)?;
        let mut pool = Vec::new();
        for path in paths.iter().take(3) {
            let candidate: String = path
                .segments
                .iter()
                .map(|s| s[0].surface.as_str())
                .collect();
            if !candidate.is_empty() && !pool.contains(&candidate) {
                pool.push(candidate);
            }
        }
        // Paths are deduplicated by segmentation. Also expose homophones.
        if let Some(path) = paths.first() {
            'segments: for (i, segment) in path.segments.iter().enumerate() {
                for alternative in segment.iter().skip(1).take(12) {
                    if alternative.yomi != segment[0].yomi {
                        continue;
                    }
                    let candidate: String = path
                        .segments
                        .iter()
                        .enumerate()
                        .map(|(j, s)| {
                            if i == j {
                                alternative.surface.as_str()
                            } else {
                                s[0].surface.as_str()
                            }
                        })
                        .collect();
                    if !pool.contains(&candidate) {
                        pool.push(candidate);
                    }
                    if pool.len() >= 10 {
                        break 'segments;
                    }
                }
            }
        }
        println!("{}", serde_json::to_string(&pool)?);
        io::stdout().flush()?;
    }
    Ok(())
}
