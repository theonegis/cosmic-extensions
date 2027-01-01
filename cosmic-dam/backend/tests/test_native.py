from pathlib import Path
import tempfile
import unittest

from dam import native


class NativeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.home = Path(temp.name)

    def test_font_no_plain_digits_and_all_sequences(self):
        samples = native.SEQUENCES
        ok = '\n'.join(s+': 15' for s in samples)
        zeros = '0123456789:'+' 0'*10
        self.assertTrue(native.digit_free(zeros,ok))
        self.assertFalse(native.digit_free(zeros[:-1]+'3',ok))
        for bad in ['', ok[:-2]+'0',ok+' 2',ok.replace('15','0')]:
            self.assertFalse(native.digit_free(zeros,bad))

    def test_state_checks_ignore_damaged_records(self):
        d = self.home/'.local/state/desktop-appearance-manager/native'
        d.mkdir(parents=True)
        (d/'wechat.json').write_text('{"packages": []}')
        (d/'notifications.json').write_text('{"packages": "malformed"}')
        result = native.summary(self.home)
        self.assertEqual(result['微信 Emoji 字体'],'待核验')
        self.assertNotIn('通知弹窗',result)
