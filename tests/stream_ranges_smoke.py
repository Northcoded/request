"""Exercise the operator probe without live tokens, networking or media."""
import sys
import tempfile
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "deploy"))
import check_stream as checker

base = "http://127.0.0.1:8787"
cdn = "https://cdn.torbox.app/fixture?signature=hidden"


def response(status, location=None, span=None, size=1024):
    obj = Mock(status=status)
    obj.getheader.side_effect = {"Location": location, "Content-Range": span}.get
    obj.read.return_value = b"x" * size
    return obj


with tempfile.TemporaryDirectory() as folder, patch("http.client.HTTPConnection") as app, \
        patch("http.client.HTTPSConnection") as edge:
    path = Path(folder, "movie.strm")
    path.write_text(base + "/stream/" + "a" * 43 + "\n")
    first = app.return_value.getresponse
    last = edge.return_value.getresponse
    first.return_value = response(307, cdn)
    last.side_effect = [response(206, span="bytes 0-1023/8192"),
                        response(206, span="bytes 7168-8191/8192")]
    assert checker.probe(base, path) == 8192
    for client in (app, edge):
        calls = client.return_value.request.call_args_list
        assert [c.kwargs["headers"]["Range"] for c in calls] == ["bytes=0-1023", "bytes=7168-8191"]
    last.side_effect = None
    for redirect, result in [
        (response(404), None),
        (response(307, "https://cdn.torbox.app.invalid/hidden"), None),
        (response(307, cdn), response(200)),
        (response(307, cdn), response(206, span="bytes 1-1024/8192")),
        (response(307, cdn), response(206, span="bytes 0-1023/8192", size=1)),
    ]:
        first.return_value = redirect
        last.return_value = result
        edge.reset_mock()
        try:
            checker.probe(base, path)
        except checker.CheckError as exc:
            assert "hidden" not in str(exc)
            if result is None:
                edge.assert_not_called()
        else:
            raise AssertionError("Bad range or redirect was accepted")
    app.reset_mock()
    path.write_text("https://example.org/movie.mp4")
    try:
        checker.probe(base, path)
    except checker.CheckError:
        app.assert_not_called()
    else:
        raise AssertionError("Foreign stream was accepted")
print("Stream range probe checks passed")
