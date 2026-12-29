# References

`hirsel.ai/strsim` uses the repository MIT license. Its metric definitions,
Unicode scalar semantics, algorithms, and reference test vectors were informed
by and ported from:

* [rapidfuzz/strsim-rs](https://github.com/rapidfuzz/strsim-rs/tree/186d59bb71c7797915f9113f86489c9a4bf4268a)
  informed Levenshtein, normalized Levenshtein, Optimal String Alignment (OSA),
  linear-space unrestricted Damerau-Levenshtein (after Chunchun Zhao and Sartaj
  Sahni, *Linear space string correction algorithm using the Damerau-Levenshtein
  distance*), normalized Damerau-Levenshtein, Hamming distance, Jaro,
  Jaro-Winkler, bigram Sørensen-Dice similarity, and the reference test suite
  (`src/lib.rs` and `tests/lib.rs`).
* Heikki Vesalainen, [An O(N) bit-parallel algorithm for the unrestricted
  Damerau-Levenshtein distance](https://doi.org/10.5281/zenodo.19255200),
  and the [RapidFuzz C++ implementation](https://github.com/rapidfuzz/rapidfuzz-cpp/blob/f2c8cb2e6a961ec997d2f9e2c61f0fc347bc569d/rapidfuzz/distance/DamerauLevenshtein_impl.hpp)
  informed the word recurrence used for unrestricted distance.
* [jamesturk/jellyfish](https://github.com/jamesturk/jellyfish/tree/922a6395d02bc1f405bcd6466252dfdb58225c3f)
  supplied the reference values of `jellyfish_reference_values` (`testdata/*.csv`).

## rapidfuzz/strsim-rs (MIT License)

```text
The MIT License (MIT)

Copyright (c) 2015 Danny Guo
Copyright (c) 2016 Titus Wormer <tituswormer@gmail.com>
Copyright (c) 2018 Akash Kurdekar

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## jamesturk/jellyfish (MIT License)

```text
MIT License

Copyright (c) 2015 James Turk

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## rapidfuzz/rapidfuzz-cpp (MIT License)

```text
Copyright © 2022-present Max Bachmann
Copyright © 2020 Max Bachmann
Copyright © 2011 Adam Cohen

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```
