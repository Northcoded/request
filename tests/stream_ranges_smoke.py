"""Exercise the operator probe without live tokens, networking or media."""
import sys
import tempfile
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "deploy"))
import check_stream as checker

base = "http://127.0.0.1:8787"


def response(status, span=None, size=1024):
    obj = Mock(status=status)
    obj.getheader.side_effect = lambda name, default=None: span if name == "Content-Range" and span else default
    obj.read.return_value = b"x" * size
    return obj


with tempfile.TemporaryDirectory() as folder, patch("http.client.HTTPConnection") as app:
    path = Path(folder, "movie.strm")
    path.write_text(base + "/stream/" + "a" * 43 + "\n")
    answer = app.return_value.getresponse
    answer.side_effect = [response(206, span="bytes 0-1023/8192"),
                          response(206, span="bytes 7168-8191/8192")]
    assert checker.probe(base, path) == 8192
    calls = app.return_value.request.call_args_list
    assert [c.kwargs["headers"]["Range"] for c in calls] == ["bytes=0-1023", "bytes=7168-8191"]
    answer.side_effect = None
    for bad in (response(404), response(307), response(200), response(206, span="bytes 1-1024/8192"),
                response(206, span="bytes 0-1023/8192", size=1)):
        answer.return_value = bad
        try:
            checker.probe(base, path)
        except checker.CheckError as exc:
            assert "a" * 43 not in str(exc)
        else:
            raise AssertionError("A bad answer was accepted")
    app.reset_mock()
    path.write_text("https://example.org/movie.mp4")
    try:
        checker.probe(base, path)
    except checker.CheckError:
        app.assert_not_called()
    else:
        raise AssertionError("Foreign stream was accepted")
print("Stream range probe checks passed")
