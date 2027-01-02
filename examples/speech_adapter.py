"""Connects any speech translation model to Open Translate Meet.

    pip install websockets
    python speech_adapter.py
    otm --speech bridge --speech-url ws://localhost:9000

This one only answers with the length of what it heard. Put your model into `translate`: a local
Whisper with a text model and a voice, or a cloud service. See docs/PROVIDERS.md.
"""

import asyncio
import json

from websockets.asyncio.server import serve

INPUT_RATE = 16_000


async def translate(pcm: bytes, target: str | None, glossary: list[dict], names: list[str]):
    """Gets one phrase as 16-bit mono at 16 kHz. Returns the original text, its language, the
    translated text, and the translated voice as 16-bit mono at 24 kHz. `target` is None when only
    the original words are wanted. `glossary` holds terms such as {"term": "sprint", "translation":
    "koşu"}, without a translation when they stay as they are. `names` are the people in the
    meeting."""
    seconds = len(pcm) / 2 / INPUT_RATE
    return f"{seconds:.1f} seconds of speech", "en", f"[{target}] {seconds:.1f} s", b""


async def session(socket):
    """One speaker and one target language. Audio arrives only while the person speaks."""
    target, phrase = None, bytearray()
    glossary, names = [], []
    async for message in socket:
        if isinstance(message, bytes):
            phrase += message
            continue
        event = json.loads(message)
        if event["type"] == "start":
            target = event["target"]
            glossary, names = event.get("glossary", []), event.get("names", [])
            await socket.send(json.dumps({"type": "ready"}))
        elif event["type"] == "pause" and phrase:
            text, lang, translation, voice = await translate(bytes(phrase), target, glossary, names)
            phrase.clear()
            await socket.send(json.dumps({"type": "source", "text": text, "lang": lang}))
            if target:
                await socket.send(json.dumps({"type": "translation", "text": translation}))
                if voice:
                    await socket.send(voice)


async def main():
    async with serve(session, "localhost", 9000) as server:
        print("Waiting for Open Translate Meet on ws://localhost:9000")
        await server.serve_forever()


if __name__ == "__main__":
    asyncio.run(main())
