"""Check the approval helper without publishing records to a real library."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    folder = root / "recording"
    folder.mkdir()
    command = [sys.executable, "tools/approve_audio.py", tmp, "librivox:1", "Fixture",
               "--rights", "test fixture", "--parts", "recording", "--expected-parts", "10"]
    def run():
        return subprocess.run(command, capture_output=True, text=True)
    for i in range(1, 10):
        (folder / f"audio-{i}.mp3").write_bytes(bytes([i]))
    assert "Missing" in run().stderr
    last = folder / "audio-10.mp3"
    last.write_bytes(bytes([1]))
    assert "Duplicate audio" in run().stderr
    last.write_bytes(bytes([10]))
    result = json.loads(run().stdout)[0]["tracks"]
    assert [t["path"] for t in result] == [f"recording/audio-{i}.mp3" for i in range(1,11)]
    (folder / "audio-01.mp3").write_bytes(b"x")
    assert "Duplicate or invalid" in run().stderr
    last.unlink()
    last.symlink_to(folder / "audio-1.mp3")
    assert run().returncode != 0
    print("Part ordering, missing files, duplicates and symlink checks passed")
