# Passphrase word list

`resources/wordlists/words.txt` contains 2,048 distinct lowercase everyday
English words authored for this project. It uses common objects, places,
activities, foods, seasons, and descriptions, including rainy, october, and
simply. It is original project content, not EFF's dictionary. No external
word-list download or runtime network request is needed.

The generator samples each of the six words independently with operating-system
randomness and rejection sampling, then joins them with single spaces. Six words
from this list provide 66 bits of word-selection entropy. Generated passwords
contain only lowercase letters and spaces, with no capitalization, symbol, or
number options.
