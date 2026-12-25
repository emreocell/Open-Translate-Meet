"""A bot that joins a meeting, repeats what it hears, and answers in the chat.

    pip install websockets
    python voice_bot.py ws://localhost:8080 abc-defg-hij otm_abc-defg-hij_...

Get the key in the meeting: More, Invite, Invite an AI. Replace `on_audio` and `on_text` with your
own speech or language model. The protocol is described in docs/BOTS.md.
"""

import asyncio
import json
import sys

from websockets.asyncio.client import connect


class Bot:
    def __init__(self, socket, me, rates):
        self.socket, self.me, self.rates = socket, me, rates

    async def on_audio(self, speaker: int, pcm: bytes):
        """16-bit mono samples of one person, at `output_rate`. Up to 50 times a second."""

    async def on_text(self, name: str, text: str):
        """A finished sentence, or a chat message."""
        print(f"{name}: {text}")
        if "bot" in text.lower():
            await self.send({"type": "chat", "text": f"Hello {name}, I am listening."})

    async def send(self, message: dict):
        await self.socket.send(json.dumps(message))

    async def speak(self, pcm: bytes):
        """16-bit mono samples at `input_rate`. Send them as fast as you like, the server paces them."""
        for start in range(0, len(pcm), 48_000):
            await self.socket.send(pcm[start : start + 48_000])


async def main(server: str, room: str, key: str):
    headers = {"Authorization": f"Bearer {key}"}
    async with connect(f"{server}/api/bot", additional_headers=headers) as socket:
        join = {"type": "join", "room": room, "name": "Echo", "language": "en", "listen": True}
        await socket.send(json.dumps(join))
        hello = json.loads(await socket.recv())
        if hello["type"] == "error":
            sys.exit(f"Could not join: {hello['error']}")
        bot = Bot(socket, hello["id"], hello)
        print("Joined. Press Ctrl+C to leave.")
        async for message in socket:
            if isinstance(message, bytes):
                await bot.on_audio(int.from_bytes(message[:4], "little"), message[4:])
                continue
            event = json.loads(message)
            if event["type"] == "error":
                print("The server says:", event["error"])
            elif event["type"] in ("said", "chat") and event.get("id", event.get("from")) != bot.me:
                await bot.on_text(event["name"], event["text"])


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    try:
        asyncio.run(main(*sys.argv[1:]))
    except KeyboardInterrupt:
        pass
