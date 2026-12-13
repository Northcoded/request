"""Run after cargo build and web build with Python Playwright and Chromium."""
import os
import socket
import subprocess
import tempfile
from playwright.sync_api import sync_playwright

with tempfile.TemporaryDirectory() as directory, sync_playwright() as tool:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = "127.0.0.1:%d" % sock.getsockname()[1]
    env = dict(os.environ, REQUEST_BIND=address, REQUEST_DATA_DIR=directory,
               REQUEST_ENABLE_LAN_QUEUE="true")
    for key in list(env):
        if key.startswith("REQUEST_ABS_"):
            del env[key]
    process = subprocess.Popen(["target/debug/request"], env=env)
    try:
        browser = tool.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        ctx = browser.new_context()
        errors = []
        ctx.route("**/api/v1/audiobooks/**", lambda route: route.fulfill(json=[
            dict(id="342", title="Dracula", language="English", totaltime="13:00",
                 authors=[dict(first_name="Bram", last_name="Stoker")])
        ]))
        p, q = ctx.new_page(), ctx.new_page()
        for tab in [p, q]:
            tab.set_default_timeout(7000)
            tab.on("pageerror", lambda error: errors.append(error))
            tab.goto("http://" + address, wait_until="domcontentloaded")
            tab.wait_for_function("document.querySelector('input') !== null")
        for width in (1366, 768, 360):
            p.set_viewport_size(dict(width=width, height=880))
            assert p.evaluate("document.documentElement.scrollWidth") <= width
        q.get_by_role("button", name="Activity").click()
        q.get_by_text("Live", exact=True).wait_for()
        p.get_by_text('Preview',exact=True).click()
        p.locator('dialog').get_by_text('Find recordings').click()
        p.locator('.card').first.click()
        p.get_by_text('Request recording').click()
        q.get_by_text('Cancel',exact=True).first.click()
        q.get_by_text('Retry',exact=True).first.click()
        q.get_by_text('Attempt 2',exact=False).first.wait_for()
        p.keyboard.press('Escape')
        p.get_by_role('button',name='Activity').click()
        p.get_by_text('Attempt 2',exact=False).first.wait_for()
        p.get_by_text('Timeline').first.click()
        p.get_by_text('requested ·',exact=False).first.wait_for()
        assert not errors, errors
        browser.close()
    finally:
        process.terminate()
        process.wait(timeout=5)
