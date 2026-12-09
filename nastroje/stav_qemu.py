#!/usr/bin/env python3
"""Stav procesora emulátora QEMU cez monitor, keď systém v skúške štartu neodpovedá (H132).

Dvakrát s odstupom 1 s: `info cpus` (či procesor stojí v inštrukcii WFI – „halted“) a čítač inštrukcií z
`info registers`. Procesor stále „halted“ = hosť čaká a nič ho nezobudí (stratené prerušenie časovača v emulácii
alebo všetko zablokované); bežiaci s meniacou sa adresou = hosť počíta (slučka v jadre alebo v KLÍČi – adresa pod
0xC0000000 je program používateľa). Len vypíše, nič nemení.

Použitie: python3 nastroje/stav_qemu.py <socket monitora>
Len štandardná knižnica Pythonu.
"""

import re
import socket
import sys
import time


def prikaz(s: socket.socket, text: str) -> str:
    s.sendall(f"{text}\n".encode())
    time.sleep(0.5)
    data = b""
    try:
        while True:
            kus = s.recv(65536)
            if not kus:
                break
            data += kus
            if len(kus) < 65536:
                break
    except socket.timeout:
        pass
    return data.decode("utf-8", "replace")


def main() -> int:
    if len(sys.argv) != 2:
        print("použitie: stav_qemu.py <socket monitora>", file=sys.stderr)
        return 2
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(3)
        s.connect(sys.argv[1])
        time.sleep(0.3)
        try:
            s.recv(4096)
        except socket.timeout:
            pass
        for pokus in (1, 2):
            cpus = [r.strip() for r in prikaz(s, "info cpus").splitlines() if "CPU #" in r]
            reg = prikaz(s, "info registers")
            pc = re.findall(r"\b(?:R15|PC)=([0-9a-fA-F]+)", reg)
            psr = re.findall(r"\b(?:PSR|PSTATE)=([0-9a-fA-F]+[^\r\n]*)", reg)
            print(f"QEMU stav {pokus}: {'; '.join(cpus) or 'info cpus bez odpovede'}; PC {pc[:1]}; PSR {psr[:1]}")
            if pokus == 1:
                time.sleep(1)
        s.close()
    except OSError as e:
        print(f"QEMU stav: monitor neodpovedá ({e})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
