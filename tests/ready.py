"""Wait until Request answers, however slow the machine is."""
import time
import urllib.request


def wait(address, seconds=30):
    end = time.time() + seconds
    while True:
        try:
            urllib.request.urlopen("http://%s/readyz" % address, timeout=2).close()
            return
        except OSError:
            if time.time() > end:
                raise
            time.sleep(.1)
