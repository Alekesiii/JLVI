Fonts embedded in the JLVI launcher window (loaded from this folder only, never from the network).

archivo.woff2                      Archivo, by the Archivo Project Authors (Omnibus-Type)
                                   Licence: SIL Open Font License 1.1, see OFL-archivo.txt
                                   Role: titles and key figures (wide width, heavy weights)
atkinson-hyperlegible-next.woff2   Atkinson Hyperlegible Next, by the Atkinson Hyperlegible Next Project Authors
                                   Licence: SIL Open Font License 1.1, see OFL-atkinson-hyperlegible-next.txt
                                   Role: body text
atkinson-hyperlegible-mono.woff2   Atkinson Hyperlegible Mono, by the Atkinson Hyperlegible Mono Project Authors
                                   Licence: SIL Open Font License 1.1, see OFL-atkinson-hyperlegible-mono.txt
                                   Role: paths, hashes and command output

Source: the variable TTF files of the google/fonts repository (ofl/archivo, ofl/atkinsonhyperlegiblenext,
ofl/atkinsonhyperlegiblemono). Modified with fontTools: subset to Basic Latin, Latin-1, OE/oe and common punctuation
(French text), variation axes narrowed (Archivo: weight 500-900, width 100-125; Atkinson Next: weight 400-700;
Atkinson Mono: weight 400-600), saved as WOFF2. None of these fonts declares a Reserved Font Name.
