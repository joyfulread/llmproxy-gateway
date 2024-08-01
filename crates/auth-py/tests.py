import unittest
import os
import shutil
import subprocess
from auth_py import DecodingKey, EncodingKey, UserIdClaims, KeyLoadException, EncodeException

class TestAuthPyModule(unittest.TestCase):

    @classmethod
    def setUpClass(cls):
        """Set up by generating key pairs."""
        cls.test_dir = './test_keys'
        cls.private_key_path = os.path.join(cls.test_dir, 'eddsa_test_private.pem')
        cls.public_key_path = os.path.join(cls.test_dir, 'eddsa_test_public.pem')
        cls._generate_keys(cls.test_dir)

    @classmethod
    def tearDownClass(cls):
        """Clean up by deleting the keys and temporary folder."""
        if os.path.exists(cls.test_dir):
            shutil.rmtree(cls.test_dir)

    @staticmethod
    def _generate_keys(output_directory):
        """Generate RSA key pairs using the gen_key.sh script."""
        subprocess.run(['../../scripts/gen_key.sh', 'test', output_directory], check=True)

    def test_decoding_key_initialization(self):
        """Test initializing DecodingKey with valid path."""
        decoding_key = DecodingKey(self.public_key_path)
        self.assertIsInstance(decoding_key, DecodingKey)

    def test_encoding_key_initialization(self):
        """Test initializing EncodingKey with valid path."""
        encoding_key = EncodingKey(self.private_key_path)
        self.assertIsInstance(encoding_key, EncodingKey)

    def test_encoding_decoding(self):
        """Test encoding and decoding a JWT."""
        encoding_key = EncodingKey(self.private_key_path)
        token = encoding_key.encode_user_id(1234, 3600)
        self.assertIsInstance(token, str)

        decoding_key = DecodingKey(self.public_key_path)
        claims = decoding_key.decode_user_id(token)
        assert claims is not None
        self.assertIsInstance(claims, UserIdClaims)
        self.assertEqual(claims.sub, 1234)

    def test_invalid_key_load(self):
        """Test initializing EncodingKey and DecodingKey with invalid path raises exceptions."""
        with self.assertRaises(KeyLoadException):
            DecodingKey('invalid/path/public_key.pem')

        with self.assertRaises(KeyLoadException):
            EncodingKey('invalid/path/private_key.pem')

    def test_str_repr_methods(self):
        """Test the __str__ and __repr__ methods."""
        decoding_key = DecodingKey(self.public_key_path)
        self.assertIn('DecodingKey(path=', repr(decoding_key))
        self.assertIn(self.public_key_path, str(decoding_key))

        encoding_key = EncodingKey(self.private_key_path)
        self.assertIn('EncodingKey(path=', repr(encoding_key))
        self.assertIn(self.private_key_path, str(encoding_key))

        token = encoding_key.encode_user_id(1234, 3600)
        claims = decoding_key.decode_user_id(token)
        self.assertIn('UserIdClaims(sub=', repr(claims))
        self.assertIn('sub: 1234 and exp:', str(claims))

if __name__ == '__main__':
    unittest.main()
