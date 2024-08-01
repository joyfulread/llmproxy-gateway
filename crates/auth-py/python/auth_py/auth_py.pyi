from typing import Optional

class UserIdClaims:
    """A class representing the claims for a user ID in a JWT."""

    @property
    def sub(self) -> int:
        """Gets the subject (`sub`) claim in the JWT."""
        ...

    @property
    def exp(self) -> int:
        """Gets the expiration (`exp`) claim in the JWT."""
        ...

    def __repr__(self) -> str:
        """Provides a string representation of the UserIdClaims for debugging."""
        ...

    def __str__(self) -> str:
        """Provides a user-friendly string representation of the UserIdClaims."""
        ...


class DecodingKey:
    """A class for handling the decoding key for JWTs."""

    def __init__(self, path: str) -> None:
        """
        Creates a new DecodingKey object.

        Arguments:
            path (str): The file path to load the decoding key from.
        """
        ...

    def decode_user_id(self, token: str) -> Optional[UserIdClaims]:
        """
        Decodes a JWT and extracts the user ID claims.

        Arguments:
            token (str): The JWT to decode.

        Returns:
            Optional[UserIdClaims]: The claims of the user ID, or None if decoding fails.
        """
        ...

    def __repr__(self) -> str:
        """Provides a string representation of the DecodingKey for debugging."""
        ...

    def __str__(self) -> str:
        """Provides a user-friendly string representation of the DecodingKey."""
        ...


class EncodingKey:
    """A class for handling the encoding key for JWTs."""

    def __init__(self, path: str) -> None:
        """
        Creates a new EncodingKey object.

        Arguments:
            path (str): The file path to load the encoding key from.
        """
        ...

    def encode_user_id(self, sub: int, valid_for: int) -> str:
        """
        Encodes a user ID and generates a JWT.

        Arguments:
            sub (int): The subject (user ID) to encode in the JWT.
            valid_for (int): The number of seconds for which the token is valid.

        Returns:
            str: The generated JWT.

        Raises:
            EncodeException: If encoding the JWT fails.
        """
        ...

    def __repr__(self) -> str:
        """Provides a string representation of the EncodingKey for debugging."""
        ...

    def __str__(self) -> str:
        """Provides a user-friendly string representation of the EncodingKey."""
        ...


class KeyLoadException(Exception):
    """Raised when failed to read key."""
    ...


class EncodeException(Exception):
    """Raised when failed to encode key (should never happend in theory)."""
    ...
