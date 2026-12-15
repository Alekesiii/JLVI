"""Check the combined Windows package before publication, including Agility SDK."""
from hashlib import sha256
from pathlib import Path
import sys
import zipfile

AGILITY = {
    "D3D12Core.dll": "70a6d47d335b4a15180544c01a35b84474522a369dc582d85fe057313a3aeaa0",
    "LICENSE.txt": "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af",
    "LICENSE-CODE.txt": "903df5512f7d02609fed0c780a9b704f5a3eeb6e4d84ebe42a29845c81899a3c",
    "distributable files.txt": "18be111795af241547e17596a010cb7606aa8670d9a26096425ba46a0f76ef9e",
}


def check(path):
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if len(set(n.casefold() for n in names)) != len(names) or archive.testzip():
            raise ValueError("Duplicate or corrupt ZIP entries")
        for exe in ("jlvi.exe", "launcher/jlvi-lanceur.exe", "launcher/jlvi-launcher.exe"):
            if not archive.read(exe).startswith(b"MZ"):
                raise ValueError(exe)
        for name, digest in AGILITY.items():
            entry = "D3D12/" + name
            if entry not in names or sha256(archive.read(entry)).hexdigest() != digest:
                raise ValueError("Missing or incorrect " + entry)


if __name__ == "__main__":
    check(Path(sys.argv[1]))
    print("Windows ZIP and Agility SDK verified")
