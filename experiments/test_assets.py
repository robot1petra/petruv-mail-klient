from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import assets
from corpus import digest,encode

class Integrity(unittest.TestCase):
    def test_pinned_load(self):
        with tempfile.TemporaryDirectory() as root:
            directory=Path(root)
            data=b"synthetic model"
            path=directory/"control.bin"
            manifest=[dict(file=path.name,bytes=len(data),sha256=digest(data))]
            (directory/"models.json").write_bytes(encode(manifest))
            with patch.object(assets,"__file__",str(directory/"assets.py")):
                with self.assertRaises(FileNotFoundError):
                    assets.verified(directory,path.name)
                path.write_bytes(data)
                self.assertEqual(assets.verified(directory,path.name),path.resolve())
                for invalid in [data[:-1],bytes(len(data))]:
                    path.write_bytes(invalid)
                    with self.assertRaises(ValueError):
                        assets.verified(directory,path.name)
                with self.assertRaises(ValueError):
                    assets.verified(directory,"unlisted.bin")
                (directory/"models.json").write_bytes(encode(manifest*2))
                with self.assertRaises(ValueError):
                    assets.verified(directory,path.name)
