"""Windows transport contract for the shared Python feature template."""
import importlib.util
import json
import os
from pathlib import Path
import unittest

template = Path(__file__).resolve().parents[1] / "Scripts/feature/feature.py"
spec = importlib.util.spec_from_file_location("feature", template)
feature = importlib.util.module_from_spec(spec)
spec.loader.exec_module(feature)


class WindowsPipe(unittest.TestCase):
    def test_identifies_on_the_inherited_windows_pipe_before_registering(self):
        import io
        from unittest.mock import patch
        address = r"\\.\pipe\drift-1-demo"
        replies = io.BytesIO(b'{"id":1,"ok":true,"result":{}}\n')
        sent = io.BytesIO()
        with patch.dict(os.environ, {"DRIFT_SOCKET": address, "DRIFT_TOKEN": "local"}), \
             patch.object(feature.sys, "platform", "win32"), \
             patch("builtins.open", return_value=replies) as opened, \
             patch("io.BufferedRWPair", return_value=io.BufferedRWPair(replies, sent)), \
             patch("socket.socket") as socket_factory:
            socket_factory.return_value.makefile.return_value.readline.return_value = replies.getvalue()
            client = feature.Drift()
            self.assertFalse(socket_factory.called)
            self.assertEqual(opened.call_args.args[0], address)
            self.assertEqual(client.asked, 1)
            self.assertEqual(json.loads(sent.getvalue())["args"]["token"], "local")
            client.lines.close()
