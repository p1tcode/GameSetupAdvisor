#!/usr/bin/python3 -I
"""Inert pipe fixture. No GTK, display, bus, network, subprocess or product code."""
import os
from pathlib import Path
import time

runtime = Path(os.environ['XDG_RUNTIME_DIR'])
deadline = time.monotonic() + 3
while not (runtime / 'emit').exists():
    if time.monotonic() >= deadline:
        raise SystemExit(2)
    time.sleep(.002)
mode = os.environ.get('PUBLICATION_FIXTURE', 'valid')
lines = [b'GSA_DISPLAY_BACKEND=wayland']
if mode == 'empty':
    lines = []
elif mode == 'parser':
    lines.append(b'[00:00:00.1] malformed synthetic protocol')
elif mode == 'privacy':
    lines.append(b'SYNTHETIC_SECRET_DO_NOT_EXPORT')
elif mode != 'partial':
    lines += [
        b'[00:00:01.1] {Default Queue} -> wl_compositor#4.create_surface(new id wl_surface#10)',
        b'[00:00:01.2] {Default Queue} -> xdg_wm_base#5.get_xdg_surface(new id xdg_surface#11, wl_surface#10)',
        b'[00:00:01.3] {Default Queue} -> xdg_surface#11.get_toplevel(new id xdg_toplevel#12)',
        b'[00:00:01.4] {Default Queue} -> wl_surface#10.commit()',
        b'[00:00:01.5] {Default Queue} xdg_surface#11.configure(23)',
        b'[00:00:01.6] {Default Queue} -> xdg_surface#11.ack_configure(23)',
        b'[00:00:01.7] {Default Queue} -> wl_surface#10.attach(wl_buffer#30, 0, 0)',
        b'[00:00:01.8] {Default Queue} -> wl_surface#10.frame(new id wl_callback#31)',
        b'[00:00:01.9] {Default Queue} -> wl_surface#10.commit()',
        b'[00:00:02.0] {Default Queue} wl_callback#31.done(99)',
    ]
for line in lines:
    os.write(2, line + b'\n')
if mode == 'partial':
    os.write(2, b'unterminated synthetic line')
    os.close(2)
(runtime / 'ready').touch()
# Parent cleanup always reaps this direct owned emitter. This timeout is merely
# a failsafe, not a production inspection-worker lifetime adjustment.
time.sleep(3)
