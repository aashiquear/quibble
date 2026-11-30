//! Quick help. Kept in the core so every surface shows the same words.

use serde_json::{json, Value};

pub fn topics() -> Value {
    json!([
        {
            "id": "start", "icon": "🚀", "title": "Get started in three steps",
            "steps": [
                "Install Ollama from ollama.com (or skip this and use a cloud API key instead).",
                "Open Settings → AI. Press “Recommend a model”, copy the `ollama pull …` line it gives you into a terminal, and wait for the download.",
                "Press “Test connection”. When Quibble says “ready”, start typing anywhere — spelling and grammar work straight away, even with no AI at all."
            ]
        },
        {
            "id": "ollama", "icon": "🦙", "title": "Connect Ollama (local)",
            "steps": [
                "Ollama listens on http://localhost:11434. Leave the server address blank to use that.",
                "Browser extension only: the extension rewrites its own request headers so Ollama accepts them. If you still see “403”, start Ollama with OLLAMA_ORIGINS=chrome-extension://* (see docs/SETUP.md).",
                "Ollama cloud models (their tag contains “cloud”) run on Ollama's servers through the same local app. Run `ollama signin` once."
            ]
        },
        {
            "id": "cloud", "icon": "☁️", "title": "Use a cloud API instead",
            "steps": [
                "Settings → AI → Provider. “OpenAI-compatible” covers OpenAI, OpenRouter, Groq, Mistral, LM Studio and most others: paste the base URL, your key and a model name.",
                "“Anthropic” talks to the Claude API directly.",
                "Your key is stored on this device only. Text is sent to the provider you choose, and nowhere else."
            ]
        },
        {
            "id": "check", "icon": "✍️", "title": "Checking as you type",
            "steps": [
                "Wavy underlines: red = spelling, amber = grammar and punctuation, green = clarity and style.",
                "Click an underlined word to see the fix. “Add to dictionary” teaches Quibble a name or term for good.",
                "The little librarian badge in the corner of a text box shows the issue count. Click it for scores, “Fix all”, and the AI deep check.",
                "Turn on Picky mode in Settings for filler words, passive voice and long sentences."
            ]
        },
        {
            "id": "rewrite", "icon": "🎭", "title": "Rewrite in another tone",
            "steps": [
                "Select text in any text box. A small bubble appears — pick Formal, Friendly, Shorter and so on.",
                "Review the rewrite in the pop-up, then press Replace or Copy. Nothing changes until you say so.",
                "On the desktop, select text in any app and press Ctrl/⌘+Shift+Q for the same pop-up."
            ]
        },
        {
            "id": "draft", "icon": "📝", "title": "Draft from a prompt, files or a web page",
            "steps": [
                "Open the side bar (or the Write tab in the app). Describe what you need.",
                "Attach Word, PDF, Markdown or text files, or paste a web address, and Quibble grounds the draft in them.",
                "When the draft appears: Copy, Save to this device, Save to Google Drive, or Send to notebook. Tone chips under the draft re-voice it."
            ]
        },
        {
            "id": "scores", "icon": "📊", "title": "What the scores mean",
            "steps": [
                "Overall: 100 minus weighted issues per 100 words.",
                "Tone bars: how formal, casual, confident… the text reads, from word choice and punctuation.",
                "Readability: Flesch reading ease and grade level.",
                "AI-likeness: a rough stylistic estimate. It is not proof of anything and it does flag human writing sometimes."
            ]
        },
        {
            "id": "notebook", "icon": "📓", "title": "Notebooks",
            "steps": [
                "A notebook has chapters; a chapter has pages. Use the left rail to add, rename and reorder.",
                "Paper: ruled, graph, dotted, Cornell, legal or blank. Drag the line-gap slider and your text re-flows to stay on the lines.",
                "Draw mode: pen, pencil, highlighter and eraser with mouse, finger or a pressure-sensitive stylus.",
                "Add sticky notes, stickers, images, maths (LaTeX) and symbols from the Insert menu; drag to reposition.",
                "Choose “This device” or “Google Drive” once per notebook. After that it saves itself."
            ]
        },
        {
            "id": "drive", "icon": "🗂️", "title": "Google Drive",
            "steps": [
                "Quibble uses your own Google OAuth client ID, so no third party sits between you and your Drive. docs/SETUP.md walks through creating one (about five minutes).",
                "Quibble asks for the “drive.file” permission only: it can see files it created, nothing else in your Drive.",
                "Notebooks live in a “Quibble” folder and open on any device signed in to the same Google account."
            ]
        },
        {
            "id": "privacy", "icon": "🔒", "title": "Privacy",
            "steps": [
                "Spelling, grammar rules, scores and writing habits run on your device and are never uploaded.",
                "AI features send the text you act on to the model you configured — your own Ollama, or the cloud provider you picked.",
                "Password fields, card-number fields and sites on your block list are never read."
            ]
        }
    ])
}
