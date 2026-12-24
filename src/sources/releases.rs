use std::time::Duration;

use anyhow::Result;

use crate::{
    sources::{
        Context, Source,
        parse::{entries, published},
    },
    state::{Feed, Item, Update},
    utils::clean,
};

pub const SOURCE: Source = Source {
    name: "releases",
    interval: Duration::from_mins(5),
    fetch,
};

const STAGES: &[(&str, &str)] = &[
    ("Announced", "soon"),
    ("Leak", "leak"),
    ("New model", "new"),
    ("Open weights", "open"),
];

const OTHER_MODALITIES: &[&str] = &[
    "3d",
    "asr",
    "audio",
    "avatar",
    "duplex",
    "embed",
    "embedding",
    "flux",
    "image",
    "imagen",
    "kling",
    "lipsync",
    "live",
    "lyria",
    "music",
    "ocr",
    "pixverse",
    "realtime",
    "rerank",
    "reranker",
    "robotics",
    "runway",
    "seedance",
    "seed3d",
    "seedream",
    "sora",
    "speech",
    "stt",
    "suno",
    "transcribe",
    "tts",
    "ttv",
    "veo",
    "video",
    "voice",
    "voxtral",
    "whisper",
    "world",
];

const OTHER_MAKERS: &[&str] = &["ElevenLabs", "Kling AI", "PixVerse"];

fn is_chat_model(model: &str, maker: &str) -> bool {
    !OTHER_MAKERS.contains(&maker)
        && !model
            .to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| OTHER_MODALITIES.contains(&word))
}

fn parse(text: &str) -> Result<Vec<Item>> {
    let items = entries(text)?
        .into_iter()
        .filter_map(|entry| {
            let title = clean(&entry.title.as_ref()?.content);
            let (stage, release) = title.split_once(": ")?;
            let (model, maker) = release
                .strip_suffix(')')
                .and_then(|release| release.rsplit_once(" ("))
                .unwrap_or((release, ""));
            let tag = STAGES
                .iter()
                .find(|(name, _)| *name == stage)
                .map_or(stage, |(_, tag)| *tag);
            let link = entry.links.first()?.href.clone();
            is_chat_model(model, maker).then(|| Item {
                tag: tag.to_owned(),
                title: model.to_owned(),
                detail: maker.to_owned(),
                link,
                published: published(&entry).unwrap_or_default(),
                date_only: false,
                discussion: None,
            })
        })
        .collect();
    Ok(items)
}

fn fetch(context: &Context) -> Result<Update> {
    let items = parse(&context.text("https://live.aitracker.bot/feeds/all.json")?)?;
    Ok(Update::Feed(Feed::Releases, items))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_chat_models() {
        for (model, maker) in [
            ("claude-opus-5-6", "Anthropic"),
            ("gemini-helium", "Google"),
            ("glm-5.4", "Z.ai"),
        ] {
            assert!(is_chat_model(model, maker), "{model}");
        }
        for (model, maker) in [
            ("eleven_lipsync_v1", "ElevenLabs"),
            ("gpt-live-1.2", "OpenAI"),
            ("muse-video-2.0", "Meta"),
            ("seed-world-1-0", "ByteDance"),
            ("voxtral-mini-transcribe-3.1", "Mistral AI"),
        ] {
            assert!(!is_chat_model(model, maker), "{model}");
        }
    }
}
