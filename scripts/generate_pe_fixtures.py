#!/usr/bin/env python3
"""Deterministic PE data fixtures, never loaded or executed; no compiler needed."""
import argparse
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parent.parent


def fixture(bits):
    data = bytearray(0xA00)

    def put(at, fmt, *values):
        struct.pack_into('<' + fmt, data, at, *values)

    def text(at, value):
        data[at:at + len(value)] = value

    text(0, b'MZ')
    put(0x3C, 'I', 0x80)
    text(0x80, b'PE\0\0')
    optional_size = 0xE0 if bits == 32 else 0xF0
    put(0x84, 'HHIIIHH', 0x14C if bits == 32 else 0x8664, 1, 0, 0, 0,
        optional_size, 0x2102)
    opt = 0x98
    put(opt, 'H', 0x10B if bits == 32 else 0x20B)
    if bits == 32:
        put(opt + 28, 'I', 0x10000000)
    else:
        put(opt + 24, 'Q', 0x180000000)
    put(opt + 32, 'II', 0x1000, 0x200)
    put(opt + 56, 'II', 0x2000, 0x200)
    put(opt + 68, 'H', 3)
    directory = opt + (96 if bits == 32 else 112)
    put(directory - 4, 'I', 16)
    put(directory, 'II', 0x1200, 0x100)
    put(directory + 8, 'II', 0x1100, 40)
    put(directory + 16, 'II', 0x1300, 0x200)
    section = opt + optional_size
    text(section, b'.rdata\0\0')
    put(section + 8, 'IIII', 0x800, 0x1000, 0x800, 0x200)
    put(section + 36, 'I', 0x40000040)  # initialized, readable data; not executable
    # Normal import: D3D12CreateDevice from d3d12.dll.
    put(0x300, 'IIIII', 0x1140, 0, 0, 0x1180, 0x1160)
    put(0x340, 'I' if bits == 32 else 'Q', 0x11A0)
    put(0x360, 'I' if bits == 32 else 'Q', 0x11A0)
    text(0x380, b'd3d12.dll\0')
    text(0x3A2, b'D3D12CreateDevice\0')
    # Export: vkGetInstanceProcAddr. Private module name must never be exported.
    put(0x400, 'IIHHIIIIIII', 0, 0, 0, 0, 0x1260, 1, 1, 1, 0x1230, 0x1234, 0x1238)
    put(0x430, 'I', 0x1000)
    put(0x434, 'I', 0x1280)
    put(0x438, 'H', 0)
    text(0x460, b'PRIVATE-FIXTURE-NAME.dll\0')
    text(0x480, b'vkGetInstanceProcAddr\0')
    # RT_VERSION -> ID 1 -> language 0x409 -> fixed numeric version.
    for table in (0x500, 0x520, 0x540):
        put(table + 14, 'H', 1)
    put(0x510, 'II', 16, 0x80000020)
    put(0x530, 'II', 1, 0x80000040)
    put(0x550, 'II', 0x409, 0x60)
    put(0x560, 'IIII', 0x1380, 92, 0, 0)
    put(0x580, 'HHH', 92, 52, 0)
    text(0x586, 'VS_VERSION_INFO\0'.encode('utf-16le'))
    put(0x5A8, 'IIIIIIIIIIIII', 0xFEEF04BD, 0x10000, 0x10002, 0x30004,
        0x50006, 0x70008, 0, 0, 0x40004, 2, 0, 0, 0)
    return bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    directory = ROOT / 'tests/fixtures/pe'
    directory.mkdir(parents=True, exist_ok=True)
    for bits in (32, 64):
        path = directory / f'pe{bits}.bin'
        expected = fixture(bits)
        if args.check:
            assert path.read_bytes() == expected, f'{path.name}: regenerate fixtures'
        else:
            path.write_bytes(expected)
    print('Synthetic PE32/PE32+ fixtures verified.' if args.check else 'Synthetic PE fixtures generated.')


if __name__ == '__main__':
    main()
