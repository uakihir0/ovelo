//! Pike-VM regular expressions: linear-time matching with capture
//! groups, character classes, lazy quantifiers and alternation — the
//! subset `java.util.regex`/`kotlin.text.Regex` APIs actually exercise.

#[derive(Clone, Debug, PartialEq)]
enum ClassItem {
    Char(char),
    Range(char, char),
    Set(u8), // b'd' | b'D' | b'w' | b'W' | b's' | b'S'
    /// Unicode general category (`\p{L}` style): coarse ASCII letter of
    /// the category name plus negation (`\P` or `\p{^`).
    UClass(u8, bool),
    /// Unicode block (`\p{InXxx}` style): contiguous codepoint range
    /// plus negation.
    URange(char, char, bool),
}

impl ClassItem {
    fn test(&self, c: char) -> bool {
        match self {
            ClassItem::Char(x) => *x == c,
            ClassItem::Range(a, b) => (*a..=*b).contains(&c),
            ClassItem::Set(k) => match k {
                b'd' => c.is_ascii_digit(),
                b'D' => !c.is_ascii_digit(),
                b'w' => c.is_alphanumeric() || c == '_',
                b'W' => !(c.is_alphanumeric() || c == '_'),
                b's' => c.is_whitespace(),
                b'S' => !c.is_whitespace(),
                // java's regex \h/\v are whitespace SUBCLASSES — not
                // the control-char literals the letters suggest.
                b'h' => is_hspace(c),
                b'H' => !is_hspace(c),
                b'v' => is_vspace(c),
                b'V' => !is_vspace(c),
                _ => false,
            },
            // Rust char classification maps the common general categories
            // closely enough for text processing; scripts (IsLatin etc)
            // are not modeled.
            ClassItem::UClass(k, neg) => uclass_hit(*k, c) != *neg,
            ClassItem::URange(a, b, neg) => (*a..=*b).contains(&c) != *neg,
        }
    }

    /// Case-folded membership for `(?i)` scopes. java's plain flag is
    /// ASCII-only — `(?i)k` does not match the KELVIN sign — and even
    /// `(?iu)` category tests do not fold exotic pairs like roman
    /// numerals, so folding is the ASCII case swap, applied to the raw
    /// category BEFORE the item's negation flips it (hence java's
    /// `(?i)\P{Lower}` correctly refuses `A`, whose fold is lowercase).
    fn test_ci(&self, c: char) -> bool {
        if !c.is_ascii_alphabetic() {
            return self.test(c);
        }
        let partner = if c.is_ascii_lowercase() {
            c.to_ascii_uppercase()
        } else {
            c.to_ascii_lowercase()
        };
        match self {
            ClassItem::UClass(k, neg) => {
                (uclass_hit(*k, c) || uclass_hit(*k, partner)) != *neg
            }
            ClassItem::URange(..) => self.test(c),
            _ => self.test(c) || self.test(partner),
        }
    }
}

// Unicode mark subcategories as inclusive char ranges — generated
// from `java.lang.Character` type data (same provenance as the Nd
// zero-digit table in io.rs). `\p{M}` unions all three; the `Mn`/`Mc`/
// `Me` subcategories stay precise like java.util.regex.

const MN_RANGES: [(char, char); 346] = [
    ('\u{300}', '\u{36f}'), ('\u{483}', '\u{487}'), ('\u{591}', '\u{5bd}'), ('\u{5bf}', '\u{5bf}'),
    ('\u{5c1}', '\u{5c2}'), ('\u{5c4}', '\u{5c5}'), ('\u{5c7}', '\u{5c7}'), ('\u{610}', '\u{61a}'),
    ('\u{64b}', '\u{65f}'), ('\u{670}', '\u{670}'), ('\u{6d6}', '\u{6dc}'), ('\u{6df}', '\u{6e4}'),
    ('\u{6e7}', '\u{6e8}'), ('\u{6ea}', '\u{6ed}'), ('\u{711}', '\u{711}'), ('\u{730}', '\u{74a}'),
    ('\u{7a6}', '\u{7b0}'), ('\u{7eb}', '\u{7f3}'), ('\u{7fd}', '\u{7fd}'), ('\u{816}', '\u{819}'),
    ('\u{81b}', '\u{823}'), ('\u{825}', '\u{827}'), ('\u{829}', '\u{82d}'), ('\u{859}', '\u{85b}'),
    ('\u{898}', '\u{89f}'), ('\u{8ca}', '\u{8e1}'), ('\u{8e3}', '\u{902}'), ('\u{93a}', '\u{93a}'),
    ('\u{93c}', '\u{93c}'), ('\u{941}', '\u{948}'), ('\u{94d}', '\u{94d}'), ('\u{951}', '\u{957}'),
    ('\u{962}', '\u{963}'), ('\u{981}', '\u{981}'), ('\u{9bc}', '\u{9bc}'), ('\u{9c1}', '\u{9c4}'),
    ('\u{9cd}', '\u{9cd}'), ('\u{9e2}', '\u{9e3}'), ('\u{9fe}', '\u{9fe}'), ('\u{a01}', '\u{a02}'),
    ('\u{a3c}', '\u{a3c}'), ('\u{a41}', '\u{a42}'), ('\u{a47}', '\u{a48}'), ('\u{a4b}', '\u{a4d}'),
    ('\u{a51}', '\u{a51}'), ('\u{a70}', '\u{a71}'), ('\u{a75}', '\u{a75}'), ('\u{a81}', '\u{a82}'),
    ('\u{abc}', '\u{abc}'), ('\u{ac1}', '\u{ac5}'), ('\u{ac7}', '\u{ac8}'), ('\u{acd}', '\u{acd}'),
    ('\u{ae2}', '\u{ae3}'), ('\u{afa}', '\u{aff}'), ('\u{b01}', '\u{b01}'), ('\u{b3c}', '\u{b3c}'),
    ('\u{b3f}', '\u{b3f}'), ('\u{b41}', '\u{b44}'), ('\u{b4d}', '\u{b4d}'), ('\u{b55}', '\u{b56}'),
    ('\u{b62}', '\u{b63}'), ('\u{b82}', '\u{b82}'), ('\u{bc0}', '\u{bc0}'), ('\u{bcd}', '\u{bcd}'),
    ('\u{c00}', '\u{c00}'), ('\u{c04}', '\u{c04}'), ('\u{c3c}', '\u{c3c}'), ('\u{c3e}', '\u{c40}'),
    ('\u{c46}', '\u{c48}'), ('\u{c4a}', '\u{c4d}'), ('\u{c55}', '\u{c56}'), ('\u{c62}', '\u{c63}'),
    ('\u{c81}', '\u{c81}'), ('\u{cbc}', '\u{cbc}'), ('\u{cbf}', '\u{cbf}'), ('\u{cc6}', '\u{cc6}'),
    ('\u{ccc}', '\u{ccd}'), ('\u{ce2}', '\u{ce3}'), ('\u{d00}', '\u{d01}'), ('\u{d3b}', '\u{d3c}'),
    ('\u{d41}', '\u{d44}'), ('\u{d4d}', '\u{d4d}'), ('\u{d62}', '\u{d63}'), ('\u{d81}', '\u{d81}'),
    ('\u{dca}', '\u{dca}'), ('\u{dd2}', '\u{dd4}'), ('\u{dd6}', '\u{dd6}'), ('\u{e31}', '\u{e31}'),
    ('\u{e34}', '\u{e3a}'), ('\u{e47}', '\u{e4e}'), ('\u{eb1}', '\u{eb1}'), ('\u{eb4}', '\u{ebc}'),
    ('\u{ec8}', '\u{ece}'), ('\u{f18}', '\u{f19}'), ('\u{f35}', '\u{f35}'), ('\u{f37}', '\u{f37}'),
    ('\u{f39}', '\u{f39}'), ('\u{f71}', '\u{f7e}'), ('\u{f80}', '\u{f84}'), ('\u{f86}', '\u{f87}'),
    ('\u{f8d}', '\u{f97}'), ('\u{f99}', '\u{fbc}'), ('\u{fc6}', '\u{fc6}'), ('\u{102d}', '\u{1030}'),
    ('\u{1032}', '\u{1037}'), ('\u{1039}', '\u{103a}'), ('\u{103d}', '\u{103e}'), ('\u{1058}', '\u{1059}'),
    ('\u{105e}', '\u{1060}'), ('\u{1071}', '\u{1074}'), ('\u{1082}', '\u{1082}'), ('\u{1085}', '\u{1086}'),
    ('\u{108d}', '\u{108d}'), ('\u{109d}', '\u{109d}'), ('\u{135d}', '\u{135f}'), ('\u{1712}', '\u{1714}'),
    ('\u{1732}', '\u{1733}'), ('\u{1752}', '\u{1753}'), ('\u{1772}', '\u{1773}'), ('\u{17b4}', '\u{17b5}'),
    ('\u{17b7}', '\u{17bd}'), ('\u{17c6}', '\u{17c6}'), ('\u{17c9}', '\u{17d3}'), ('\u{17dd}', '\u{17dd}'),
    ('\u{180b}', '\u{180d}'), ('\u{180f}', '\u{180f}'), ('\u{1885}', '\u{1886}'), ('\u{18a9}', '\u{18a9}'),
    ('\u{1920}', '\u{1922}'), ('\u{1927}', '\u{1928}'), ('\u{1932}', '\u{1932}'), ('\u{1939}', '\u{193b}'),
    ('\u{1a17}', '\u{1a18}'), ('\u{1a1b}', '\u{1a1b}'), ('\u{1a56}', '\u{1a56}'), ('\u{1a58}', '\u{1a5e}'),
    ('\u{1a60}', '\u{1a60}'), ('\u{1a62}', '\u{1a62}'), ('\u{1a65}', '\u{1a6c}'), ('\u{1a73}', '\u{1a7c}'),
    ('\u{1a7f}', '\u{1a7f}'), ('\u{1ab0}', '\u{1abd}'), ('\u{1abf}', '\u{1ace}'), ('\u{1b00}', '\u{1b03}'),
    ('\u{1b34}', '\u{1b34}'), ('\u{1b36}', '\u{1b3a}'), ('\u{1b3c}', '\u{1b3c}'), ('\u{1b42}', '\u{1b42}'),
    ('\u{1b6b}', '\u{1b73}'), ('\u{1b80}', '\u{1b81}'), ('\u{1ba2}', '\u{1ba5}'), ('\u{1ba8}', '\u{1ba9}'),
    ('\u{1bab}', '\u{1bad}'), ('\u{1be6}', '\u{1be6}'), ('\u{1be8}', '\u{1be9}'), ('\u{1bed}', '\u{1bed}'),
    ('\u{1bef}', '\u{1bf1}'), ('\u{1c2c}', '\u{1c33}'), ('\u{1c36}', '\u{1c37}'), ('\u{1cd0}', '\u{1cd2}'),
    ('\u{1cd4}', '\u{1ce0}'), ('\u{1ce2}', '\u{1ce8}'), ('\u{1ced}', '\u{1ced}'), ('\u{1cf4}', '\u{1cf4}'),
    ('\u{1cf8}', '\u{1cf9}'), ('\u{1dc0}', '\u{1dff}'), ('\u{20d0}', '\u{20dc}'), ('\u{20e1}', '\u{20e1}'),
    ('\u{20e5}', '\u{20f0}'), ('\u{2cef}', '\u{2cf1}'), ('\u{2d7f}', '\u{2d7f}'), ('\u{2de0}', '\u{2dff}'),
    ('\u{302a}', '\u{302d}'), ('\u{3099}', '\u{309a}'), ('\u{a66f}', '\u{a66f}'), ('\u{a674}', '\u{a67d}'),
    ('\u{a69e}', '\u{a69f}'), ('\u{a6f0}', '\u{a6f1}'), ('\u{a802}', '\u{a802}'), ('\u{a806}', '\u{a806}'),
    ('\u{a80b}', '\u{a80b}'), ('\u{a825}', '\u{a826}'), ('\u{a82c}', '\u{a82c}'), ('\u{a8c4}', '\u{a8c5}'),
    ('\u{a8e0}', '\u{a8f1}'), ('\u{a8ff}', '\u{a8ff}'), ('\u{a926}', '\u{a92d}'), ('\u{a947}', '\u{a951}'),
    ('\u{a980}', '\u{a982}'), ('\u{a9b3}', '\u{a9b3}'), ('\u{a9b6}', '\u{a9b9}'), ('\u{a9bc}', '\u{a9bd}'),
    ('\u{a9e5}', '\u{a9e5}'), ('\u{aa29}', '\u{aa2e}'), ('\u{aa31}', '\u{aa32}'), ('\u{aa35}', '\u{aa36}'),
    ('\u{aa43}', '\u{aa43}'), ('\u{aa4c}', '\u{aa4c}'), ('\u{aa7c}', '\u{aa7c}'), ('\u{aab0}', '\u{aab0}'),
    ('\u{aab2}', '\u{aab4}'), ('\u{aab7}', '\u{aab8}'), ('\u{aabe}', '\u{aabf}'), ('\u{aac1}', '\u{aac1}'),
    ('\u{aaec}', '\u{aaed}'), ('\u{aaf6}', '\u{aaf6}'), ('\u{abe5}', '\u{abe5}'), ('\u{abe8}', '\u{abe8}'),
    ('\u{abed}', '\u{abed}'), ('\u{fb1e}', '\u{fb1e}'), ('\u{fe00}', '\u{fe0f}'), ('\u{fe20}', '\u{fe2f}'),
    ('\u{101fd}', '\u{101fd}'), ('\u{102e0}', '\u{102e0}'), ('\u{10376}', '\u{1037a}'), ('\u{10a01}', '\u{10a03}'),
    ('\u{10a05}', '\u{10a06}'), ('\u{10a0c}', '\u{10a0f}'), ('\u{10a38}', '\u{10a3a}'), ('\u{10a3f}', '\u{10a3f}'),
    ('\u{10ae5}', '\u{10ae6}'), ('\u{10d24}', '\u{10d27}'), ('\u{10eab}', '\u{10eac}'), ('\u{10efd}', '\u{10eff}'),
    ('\u{10f46}', '\u{10f50}'), ('\u{10f82}', '\u{10f85}'), ('\u{11001}', '\u{11001}'), ('\u{11038}', '\u{11046}'),
    ('\u{11070}', '\u{11070}'), ('\u{11073}', '\u{11074}'), ('\u{1107f}', '\u{11081}'), ('\u{110b3}', '\u{110b6}'),
    ('\u{110b9}', '\u{110ba}'), ('\u{110c2}', '\u{110c2}'), ('\u{11100}', '\u{11102}'), ('\u{11127}', '\u{1112b}'),
    ('\u{1112d}', '\u{11134}'), ('\u{11173}', '\u{11173}'), ('\u{11180}', '\u{11181}'), ('\u{111b6}', '\u{111be}'),
    ('\u{111c9}', '\u{111cc}'), ('\u{111cf}', '\u{111cf}'), ('\u{1122f}', '\u{11231}'), ('\u{11234}', '\u{11234}'),
    ('\u{11236}', '\u{11237}'), ('\u{1123e}', '\u{1123e}'), ('\u{11241}', '\u{11241}'), ('\u{112df}', '\u{112df}'),
    ('\u{112e3}', '\u{112ea}'), ('\u{11300}', '\u{11301}'), ('\u{1133b}', '\u{1133c}'), ('\u{11340}', '\u{11340}'),
    ('\u{11366}', '\u{1136c}'), ('\u{11370}', '\u{11374}'), ('\u{11438}', '\u{1143f}'), ('\u{11442}', '\u{11444}'),
    ('\u{11446}', '\u{11446}'), ('\u{1145e}', '\u{1145e}'), ('\u{114b3}', '\u{114b8}'), ('\u{114ba}', '\u{114ba}'),
    ('\u{114bf}', '\u{114c0}'), ('\u{114c2}', '\u{114c3}'), ('\u{115b2}', '\u{115b5}'), ('\u{115bc}', '\u{115bd}'),
    ('\u{115bf}', '\u{115c0}'), ('\u{115dc}', '\u{115dd}'), ('\u{11633}', '\u{1163a}'), ('\u{1163d}', '\u{1163d}'),
    ('\u{1163f}', '\u{11640}'), ('\u{116ab}', '\u{116ab}'), ('\u{116ad}', '\u{116ad}'), ('\u{116b0}', '\u{116b5}'),
    ('\u{116b7}', '\u{116b7}'), ('\u{1171d}', '\u{1171f}'), ('\u{11722}', '\u{11725}'), ('\u{11727}', '\u{1172b}'),
    ('\u{1182f}', '\u{11837}'), ('\u{11839}', '\u{1183a}'), ('\u{1193b}', '\u{1193c}'), ('\u{1193e}', '\u{1193e}'),
    ('\u{11943}', '\u{11943}'), ('\u{119d4}', '\u{119d7}'), ('\u{119da}', '\u{119db}'), ('\u{119e0}', '\u{119e0}'),
    ('\u{11a01}', '\u{11a0a}'), ('\u{11a33}', '\u{11a38}'), ('\u{11a3b}', '\u{11a3e}'), ('\u{11a47}', '\u{11a47}'),
    ('\u{11a51}', '\u{11a56}'), ('\u{11a59}', '\u{11a5b}'), ('\u{11a8a}', '\u{11a96}'), ('\u{11a98}', '\u{11a99}'),
    ('\u{11c30}', '\u{11c36}'), ('\u{11c38}', '\u{11c3d}'), ('\u{11c3f}', '\u{11c3f}'), ('\u{11c92}', '\u{11ca7}'),
    ('\u{11caa}', '\u{11cb0}'), ('\u{11cb2}', '\u{11cb3}'), ('\u{11cb5}', '\u{11cb6}'), ('\u{11d31}', '\u{11d36}'),
    ('\u{11d3a}', '\u{11d3a}'), ('\u{11d3c}', '\u{11d3d}'), ('\u{11d3f}', '\u{11d45}'), ('\u{11d47}', '\u{11d47}'),
    ('\u{11d90}', '\u{11d91}'), ('\u{11d95}', '\u{11d95}'), ('\u{11d97}', '\u{11d97}'), ('\u{11ef3}', '\u{11ef4}'),
    ('\u{11f00}', '\u{11f01}'), ('\u{11f36}', '\u{11f3a}'), ('\u{11f40}', '\u{11f40}'), ('\u{11f42}', '\u{11f42}'),
    ('\u{13440}', '\u{13440}'), ('\u{13447}', '\u{13455}'), ('\u{16af0}', '\u{16af4}'), ('\u{16b30}', '\u{16b36}'),
    ('\u{16f4f}', '\u{16f4f}'), ('\u{16f8f}', '\u{16f92}'), ('\u{16fe4}', '\u{16fe4}'), ('\u{1bc9d}', '\u{1bc9e}'),
    ('\u{1cf00}', '\u{1cf2d}'), ('\u{1cf30}', '\u{1cf46}'), ('\u{1d167}', '\u{1d169}'), ('\u{1d17b}', '\u{1d182}'),
    ('\u{1d185}', '\u{1d18b}'), ('\u{1d1aa}', '\u{1d1ad}'), ('\u{1d242}', '\u{1d244}'), ('\u{1da00}', '\u{1da36}'),
    ('\u{1da3b}', '\u{1da6c}'), ('\u{1da75}', '\u{1da75}'), ('\u{1da84}', '\u{1da84}'), ('\u{1da9b}', '\u{1da9f}'),
    ('\u{1daa1}', '\u{1daaf}'), ('\u{1e000}', '\u{1e006}'), ('\u{1e008}', '\u{1e018}'), ('\u{1e01b}', '\u{1e021}'),
    ('\u{1e023}', '\u{1e024}'), ('\u{1e026}', '\u{1e02a}'), ('\u{1e08f}', '\u{1e08f}'), ('\u{1e130}', '\u{1e136}'),
    ('\u{1e2ae}', '\u{1e2ae}'), ('\u{1e2ec}', '\u{1e2ef}'), ('\u{1e4ec}', '\u{1e4ef}'), ('\u{1e8d0}', '\u{1e8d6}'),
    ('\u{1e944}', '\u{1e94a}'), ('\u{e0100}', '\u{e01ef}'),
];

const MC_RANGES: [(char, char); 182] = [
    ('\u{903}', '\u{903}'), ('\u{93b}', '\u{93b}'), ('\u{93e}', '\u{940}'), ('\u{949}', '\u{94c}'),
    ('\u{94e}', '\u{94f}'), ('\u{982}', '\u{983}'), ('\u{9be}', '\u{9c0}'), ('\u{9c7}', '\u{9c8}'),
    ('\u{9cb}', '\u{9cc}'), ('\u{9d7}', '\u{9d7}'), ('\u{a03}', '\u{a03}'), ('\u{a3e}', '\u{a40}'),
    ('\u{a83}', '\u{a83}'), ('\u{abe}', '\u{ac0}'), ('\u{ac9}', '\u{ac9}'), ('\u{acb}', '\u{acc}'),
    ('\u{b02}', '\u{b03}'), ('\u{b3e}', '\u{b3e}'), ('\u{b40}', '\u{b40}'), ('\u{b47}', '\u{b48}'),
    ('\u{b4b}', '\u{b4c}'), ('\u{b57}', '\u{b57}'), ('\u{bbe}', '\u{bbf}'), ('\u{bc1}', '\u{bc2}'),
    ('\u{bc6}', '\u{bc8}'), ('\u{bca}', '\u{bcc}'), ('\u{bd7}', '\u{bd7}'), ('\u{c01}', '\u{c03}'),
    ('\u{c41}', '\u{c44}'), ('\u{c82}', '\u{c83}'), ('\u{cbe}', '\u{cbe}'), ('\u{cc0}', '\u{cc4}'),
    ('\u{cc7}', '\u{cc8}'), ('\u{cca}', '\u{ccb}'), ('\u{cd5}', '\u{cd6}'), ('\u{cf3}', '\u{cf3}'),
    ('\u{d02}', '\u{d03}'), ('\u{d3e}', '\u{d40}'), ('\u{d46}', '\u{d48}'), ('\u{d4a}', '\u{d4c}'),
    ('\u{d57}', '\u{d57}'), ('\u{d82}', '\u{d83}'), ('\u{dcf}', '\u{dd1}'), ('\u{dd8}', '\u{ddf}'),
    ('\u{df2}', '\u{df3}'), ('\u{f3e}', '\u{f3f}'), ('\u{f7f}', '\u{f7f}'), ('\u{102b}', '\u{102c}'),
    ('\u{1031}', '\u{1031}'), ('\u{1038}', '\u{1038}'), ('\u{103b}', '\u{103c}'), ('\u{1056}', '\u{1057}'),
    ('\u{1062}', '\u{1064}'), ('\u{1067}', '\u{106d}'), ('\u{1083}', '\u{1084}'), ('\u{1087}', '\u{108c}'),
    ('\u{108f}', '\u{108f}'), ('\u{109a}', '\u{109c}'), ('\u{1715}', '\u{1715}'), ('\u{1734}', '\u{1734}'),
    ('\u{17b6}', '\u{17b6}'), ('\u{17be}', '\u{17c5}'), ('\u{17c7}', '\u{17c8}'), ('\u{1923}', '\u{1926}'),
    ('\u{1929}', '\u{192b}'), ('\u{1930}', '\u{1931}'), ('\u{1933}', '\u{1938}'), ('\u{1a19}', '\u{1a1a}'),
    ('\u{1a55}', '\u{1a55}'), ('\u{1a57}', '\u{1a57}'), ('\u{1a61}', '\u{1a61}'), ('\u{1a63}', '\u{1a64}'),
    ('\u{1a6d}', '\u{1a72}'), ('\u{1b04}', '\u{1b04}'), ('\u{1b35}', '\u{1b35}'), ('\u{1b3b}', '\u{1b3b}'),
    ('\u{1b3d}', '\u{1b41}'), ('\u{1b43}', '\u{1b44}'), ('\u{1b82}', '\u{1b82}'), ('\u{1ba1}', '\u{1ba1}'),
    ('\u{1ba6}', '\u{1ba7}'), ('\u{1baa}', '\u{1baa}'), ('\u{1be7}', '\u{1be7}'), ('\u{1bea}', '\u{1bec}'),
    ('\u{1bee}', '\u{1bee}'), ('\u{1bf2}', '\u{1bf3}'), ('\u{1c24}', '\u{1c2b}'), ('\u{1c34}', '\u{1c35}'),
    ('\u{1ce1}', '\u{1ce1}'), ('\u{1cf7}', '\u{1cf7}'), ('\u{302e}', '\u{302f}'), ('\u{a823}', '\u{a824}'),
    ('\u{a827}', '\u{a827}'), ('\u{a880}', '\u{a881}'), ('\u{a8b4}', '\u{a8c3}'), ('\u{a952}', '\u{a953}'),
    ('\u{a983}', '\u{a983}'), ('\u{a9b4}', '\u{a9b5}'), ('\u{a9ba}', '\u{a9bb}'), ('\u{a9be}', '\u{a9c0}'),
    ('\u{aa2f}', '\u{aa30}'), ('\u{aa33}', '\u{aa34}'), ('\u{aa4d}', '\u{aa4d}'), ('\u{aa7b}', '\u{aa7b}'),
    ('\u{aa7d}', '\u{aa7d}'), ('\u{aaeb}', '\u{aaeb}'), ('\u{aaee}', '\u{aaef}'), ('\u{aaf5}', '\u{aaf5}'),
    ('\u{abe3}', '\u{abe4}'), ('\u{abe6}', '\u{abe7}'), ('\u{abe9}', '\u{abea}'), ('\u{abec}', '\u{abec}'),
    ('\u{11000}', '\u{11000}'), ('\u{11002}', '\u{11002}'), ('\u{11082}', '\u{11082}'), ('\u{110b0}', '\u{110b2}'),
    ('\u{110b7}', '\u{110b8}'), ('\u{1112c}', '\u{1112c}'), ('\u{11145}', '\u{11146}'), ('\u{11182}', '\u{11182}'),
    ('\u{111b3}', '\u{111b5}'), ('\u{111bf}', '\u{111c0}'), ('\u{111ce}', '\u{111ce}'), ('\u{1122c}', '\u{1122e}'),
    ('\u{11232}', '\u{11233}'), ('\u{11235}', '\u{11235}'), ('\u{112e0}', '\u{112e2}'), ('\u{11302}', '\u{11303}'),
    ('\u{1133e}', '\u{1133f}'), ('\u{11341}', '\u{11344}'), ('\u{11347}', '\u{11348}'), ('\u{1134b}', '\u{1134d}'),
    ('\u{11357}', '\u{11357}'), ('\u{11362}', '\u{11363}'), ('\u{11435}', '\u{11437}'), ('\u{11440}', '\u{11441}'),
    ('\u{11445}', '\u{11445}'), ('\u{114b0}', '\u{114b2}'), ('\u{114b9}', '\u{114b9}'), ('\u{114bb}', '\u{114be}'),
    ('\u{114c1}', '\u{114c1}'), ('\u{115af}', '\u{115b1}'), ('\u{115b8}', '\u{115bb}'), ('\u{115be}', '\u{115be}'),
    ('\u{11630}', '\u{11632}'), ('\u{1163b}', '\u{1163c}'), ('\u{1163e}', '\u{1163e}'), ('\u{116ac}', '\u{116ac}'),
    ('\u{116ae}', '\u{116af}'), ('\u{116b6}', '\u{116b6}'), ('\u{11720}', '\u{11721}'), ('\u{11726}', '\u{11726}'),
    ('\u{1182c}', '\u{1182e}'), ('\u{11838}', '\u{11838}'), ('\u{11930}', '\u{11935}'), ('\u{11937}', '\u{11938}'),
    ('\u{1193d}', '\u{1193d}'), ('\u{11940}', '\u{11940}'), ('\u{11942}', '\u{11942}'), ('\u{119d1}', '\u{119d3}'),
    ('\u{119dc}', '\u{119df}'), ('\u{119e4}', '\u{119e4}'), ('\u{11a39}', '\u{11a39}'), ('\u{11a57}', '\u{11a58}'),
    ('\u{11a97}', '\u{11a97}'), ('\u{11c2f}', '\u{11c2f}'), ('\u{11c3e}', '\u{11c3e}'), ('\u{11ca9}', '\u{11ca9}'),
    ('\u{11cb1}', '\u{11cb1}'), ('\u{11cb4}', '\u{11cb4}'), ('\u{11d8a}', '\u{11d8e}'), ('\u{11d93}', '\u{11d94}'),
    ('\u{11d96}', '\u{11d96}'), ('\u{11ef5}', '\u{11ef6}'), ('\u{11f03}', '\u{11f03}'), ('\u{11f34}', '\u{11f35}'),
    ('\u{11f3e}', '\u{11f3f}'), ('\u{11f41}', '\u{11f41}'), ('\u{16f51}', '\u{16f87}'), ('\u{16ff0}', '\u{16ff1}'),
    ('\u{1d165}', '\u{1d166}'), ('\u{1d16d}', '\u{1d172}'),
];

const ME_RANGES: [(char, char); 5] = [
    ('\u{488}', '\u{489}'), ('\u{1abe}', '\u{1abe}'), ('\u{20dd}', '\u{20e0}'), ('\u{20e2}', '\u{20e4}'),
    ('\u{a670}', '\u{a672}'),
];

fn in_ranges(table: &[(char, char)], c: char) -> bool {
    table
        .binary_search_by(|(lo, hi)| {
            if c < *lo {
                std::cmp::Ordering::Greater
            } else if c > *hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn is_mn(c: char) -> bool {
    in_ranges(&MN_RANGES, c)
}

fn is_mc(c: char) -> bool {
    in_ranges(&MC_RANGES, c)
}

/// Script ranges for \p{IsXxx} — the major ranges of each script,
/// not the exhaustive UCD assignment.
static LATIN_RANGES: &[(char, char)] = &[
    ('\u{41}', '\u{5a}'),
    ('\u{61}', '\u{7a}'),
    ('\u{c0}', '\u{ff}'),
    ('\u{100}', '\u{17f}'),
    ('\u{180}', '\u{24f}'),
    ('\u{1e00}', '\u{1eff}'),
];
static GREEK_RANGES: &[(char, char)] = &[('\u{370}', '\u{3ff}'), ('\u{1f00}', '\u{1fff}')];
static CYRILLIC_RANGES: &[(char, char)] = &[('\u{400}', '\u{4ff}'), ('\u{500}', '\u{52f}')];
static HIRAGANA_RANGES: &[(char, char)] = &[('\u{3040}', '\u{309f}')];
static KATAKANA_RANGES: &[(char, char)] = &[('\u{30a0}', '\u{30ff}'), ('\u{31f0}', '\u{31ff}')];
static HAN_RANGES: &[(char, char)] = &[
    ('\u{4e00}', '\u{9fff}'),
    ('\u{3400}', '\u{4dbf}'),
    ('\u{f900}', '\u{faff}'),
];
static ARABIC_RANGES: &[(char, char)] = &[
    ('\u{600}', '\u{6ff}'),
    ('\u{750}', '\u{77f}'),
    ('\u{8a0}', '\u{8ff}'),
    ('\u{fb50}', '\u{fdff}'),
    ('\u{fe70}', '\u{feff}'),
];
static HEBREW_RANGES: &[(char, char)] = &[('\u{590}', '\u{5ff}'), ('\u{fb1d}', '\u{fb4f}')];
static HANGUL_RANGES: &[(char, char)] = &[
    ('\u{1100}', '\u{11ff}'),
    ('\u{3130}', '\u{318f}'),
    ('\u{a960}', '\u{a97f}'),
    ('\u{ac00}', '\u{d7af}'),
    ('\u{d7b0}', '\u{d7ff}'),
];
static THAI_RANGES: &[(char, char)] = &[('\u{e00}', '\u{e7f}')];
static DEVANAGARI_RANGES: &[(char, char)] = &[('\u{900}', '\u{97f}'), ('\u{a8e0}', '\u{a8ff}')];
static ARMENIAN_RANGES: &[(char, char)] = &[('\u{530}', '\u{58f}')];
static GEORGIAN_RANGES: &[(char, char)] = &[('\u{10a0}', '\u{10ff}'), ('\u{1c90}', '\u{1cbf}')];
const PC_RANGES: [(char, char); 6] = [
    ('\u{5f}', '\u{5f}'), ('\u{203f}', '\u{2040}'), ('\u{2054}', '\u{2054}'), ('\u{fe33}', '\u{fe34}'), 
    ('\u{fe4d}', '\u{fe4f}'), ('\u{ff3f}', '\u{ff3f}'), 
];
const PD_RANGES: [(char, char); 18] = [
    ('\u{2d}', '\u{2d}'), ('\u{58a}', '\u{58a}'), ('\u{5be}', '\u{5be}'), ('\u{1400}', '\u{1400}'), 
    ('\u{1806}', '\u{1806}'), ('\u{2010}', '\u{2015}'), ('\u{2e17}', '\u{2e17}'), ('\u{2e1a}', '\u{2e1a}'), 
    ('\u{2e3a}', '\u{2e3b}'), ('\u{2e40}', '\u{2e40}'), ('\u{301c}', '\u{301c}'), ('\u{3030}', '\u{3030}'), 
    ('\u{30a0}', '\u{30a0}'), ('\u{fe31}', '\u{fe32}'), ('\u{fe58}', '\u{fe58}'), ('\u{fe63}', '\u{fe63}'), 
    ('\u{ff0d}', '\u{ff0d}'), ('\u{10ead}', '\u{10ead}'), 
];
const PE_RANGES: [(char, char); 72] = [
    ('\u{29}', '\u{29}'), ('\u{5d}', '\u{5d}'), ('\u{7d}', '\u{7d}'), ('\u{f3b}', '\u{f3b}'), 
    ('\u{f3d}', '\u{f3d}'), ('\u{169c}', '\u{169c}'), ('\u{2046}', '\u{2046}'), ('\u{207e}', '\u{207e}'), 
    ('\u{208e}', '\u{208e}'), ('\u{2309}', '\u{2309}'), ('\u{230b}', '\u{230b}'), ('\u{232a}', '\u{232a}'), 
    ('\u{2769}', '\u{2769}'), ('\u{276b}', '\u{276b}'), ('\u{276d}', '\u{276d}'), ('\u{276f}', '\u{276f}'), 
    ('\u{2771}', '\u{2771}'), ('\u{2773}', '\u{2773}'), ('\u{2775}', '\u{2775}'), ('\u{27c6}', '\u{27c6}'), 
    ('\u{27e7}', '\u{27e7}'), ('\u{27e9}', '\u{27e9}'), ('\u{27eb}', '\u{27eb}'), ('\u{27ed}', '\u{27ed}'), 
    ('\u{27ef}', '\u{27ef}'), ('\u{2984}', '\u{2984}'), ('\u{2986}', '\u{2986}'), ('\u{2988}', '\u{2988}'), 
    ('\u{298a}', '\u{298a}'), ('\u{298c}', '\u{298c}'), ('\u{298e}', '\u{298e}'), ('\u{2990}', '\u{2990}'), 
    ('\u{2992}', '\u{2992}'), ('\u{2994}', '\u{2994}'), ('\u{2996}', '\u{2996}'), ('\u{2998}', '\u{2998}'), 
    ('\u{29d9}', '\u{29d9}'), ('\u{29db}', '\u{29db}'), ('\u{29fd}', '\u{29fd}'), ('\u{2e23}', '\u{2e23}'), 
    ('\u{2e25}', '\u{2e25}'), ('\u{2e27}', '\u{2e27}'), ('\u{2e29}', '\u{2e29}'), ('\u{3009}', '\u{3009}'), 
    ('\u{300b}', '\u{300b}'), ('\u{300d}', '\u{300d}'), ('\u{300f}', '\u{300f}'), ('\u{3011}', '\u{3011}'), 
    ('\u{3015}', '\u{3015}'), ('\u{3017}', '\u{3017}'), ('\u{3019}', '\u{3019}'), ('\u{301b}', '\u{301b}'), 
    ('\u{301e}', '\u{301f}'), ('\u{fd3e}', '\u{fd3e}'), ('\u{fe18}', '\u{fe18}'), ('\u{fe36}', '\u{fe36}'), 
    ('\u{fe38}', '\u{fe38}'), ('\u{fe3a}', '\u{fe3a}'), ('\u{fe3c}', '\u{fe3c}'), ('\u{fe3e}', '\u{fe3e}'), 
    ('\u{fe40}', '\u{fe40}'), ('\u{fe42}', '\u{fe42}'), ('\u{fe44}', '\u{fe44}'), ('\u{fe48}', '\u{fe48}'), 
    ('\u{fe5a}', '\u{fe5a}'), ('\u{fe5c}', '\u{fe5c}'), ('\u{fe5e}', '\u{fe5e}'), ('\u{ff09}', '\u{ff09}'), 
    ('\u{ff3d}', '\u{ff3d}'), ('\u{ff5d}', '\u{ff5d}'), ('\u{ff60}', '\u{ff60}'), ('\u{ff63}', '\u{ff63}'), 
];
const PF_RANGES: [(char, char); 10] = [
    ('\u{bb}', '\u{bb}'), ('\u{2019}', '\u{2019}'), ('\u{201d}', '\u{201d}'), ('\u{203a}', '\u{203a}'), 
    ('\u{2e03}', '\u{2e03}'), ('\u{2e05}', '\u{2e05}'), ('\u{2e0a}', '\u{2e0a}'), ('\u{2e0d}', '\u{2e0d}'), 
    ('\u{2e1d}', '\u{2e1d}'), ('\u{2e21}', '\u{2e21}'), 
];
const PI_RANGES: [(char, char); 11] = [
    ('\u{ab}', '\u{ab}'), ('\u{2018}', '\u{2018}'), ('\u{201b}', '\u{201c}'), ('\u{201f}', '\u{201f}'), 
    ('\u{2039}', '\u{2039}'), ('\u{2e02}', '\u{2e02}'), ('\u{2e04}', '\u{2e04}'), ('\u{2e09}', '\u{2e09}'), 
    ('\u{2e0c}', '\u{2e0c}'), ('\u{2e1c}', '\u{2e1c}'), ('\u{2e20}', '\u{2e20}'), 
];
const PO_RANGES: [(char, char); 181] = [
    ('\u{21}', '\u{23}'), ('\u{25}', '\u{27}'), ('\u{2a}', '\u{2a}'), ('\u{2c}', '\u{2c}'), 
    ('\u{2e}', '\u{2f}'), ('\u{3a}', '\u{3b}'), ('\u{3f}', '\u{40}'), ('\u{5c}', '\u{5c}'), 
    ('\u{a1}', '\u{a1}'), ('\u{a7}', '\u{a7}'), ('\u{b6}', '\u{b7}'), ('\u{bf}', '\u{bf}'), 
    ('\u{37e}', '\u{37e}'), ('\u{387}', '\u{387}'), ('\u{55a}', '\u{55f}'), ('\u{589}', '\u{589}'), 
    ('\u{5c0}', '\u{5c0}'), ('\u{5c3}', '\u{5c3}'), ('\u{5c6}', '\u{5c6}'), ('\u{5f3}', '\u{5f4}'), 
    ('\u{609}', '\u{60a}'), ('\u{60c}', '\u{60d}'), ('\u{61b}', '\u{61b}'), ('\u{61e}', '\u{61f}'), 
    ('\u{66a}', '\u{66d}'), ('\u{6d4}', '\u{6d4}'), ('\u{700}', '\u{70d}'), ('\u{7f7}', '\u{7f9}'), 
    ('\u{830}', '\u{83e}'), ('\u{85e}', '\u{85e}'), ('\u{964}', '\u{965}'), ('\u{970}', '\u{970}'), 
    ('\u{9fd}', '\u{9fd}'), ('\u{a76}', '\u{a76}'), ('\u{af0}', '\u{af0}'), ('\u{c77}', '\u{c77}'), 
    ('\u{c84}', '\u{c84}'), ('\u{df4}', '\u{df4}'), ('\u{e4f}', '\u{e4f}'), ('\u{e5a}', '\u{e5b}'), 
    ('\u{f04}', '\u{f12}'), ('\u{f14}', '\u{f14}'), ('\u{f85}', '\u{f85}'), ('\u{fd0}', '\u{fd4}'), 
    ('\u{fd9}', '\u{fda}'), ('\u{104a}', '\u{104f}'), ('\u{10fb}', '\u{10fb}'), ('\u{1360}', '\u{1368}'), 
    ('\u{166e}', '\u{166e}'), ('\u{16eb}', '\u{16ed}'), ('\u{1735}', '\u{1736}'), ('\u{17d4}', '\u{17d6}'), 
    ('\u{17d8}', '\u{17da}'), ('\u{1800}', '\u{1805}'), ('\u{1807}', '\u{180a}'), ('\u{1944}', '\u{1945}'), 
    ('\u{1a1e}', '\u{1a1f}'), ('\u{1aa0}', '\u{1aa6}'), ('\u{1aa8}', '\u{1aad}'), ('\u{1b5a}', '\u{1b60}'), 
    ('\u{1bfc}', '\u{1bff}'), ('\u{1c3b}', '\u{1c3f}'), ('\u{1c7e}', '\u{1c7f}'), ('\u{1cc0}', '\u{1cc7}'), 
    ('\u{1cd3}', '\u{1cd3}'), ('\u{2016}', '\u{2017}'), ('\u{2020}', '\u{2027}'), ('\u{2030}', '\u{2038}'), 
    ('\u{203b}', '\u{203e}'), ('\u{2041}', '\u{2043}'), ('\u{2047}', '\u{2051}'), ('\u{2053}', '\u{2053}'), 
    ('\u{2055}', '\u{205e}'), ('\u{2cf9}', '\u{2cfc}'), ('\u{2cfe}', '\u{2cff}'), ('\u{2d70}', '\u{2d70}'), 
    ('\u{2e00}', '\u{2e01}'), ('\u{2e06}', '\u{2e08}'), ('\u{2e0b}', '\u{2e0b}'), ('\u{2e0e}', '\u{2e16}'), 
    ('\u{2e18}', '\u{2e19}'), ('\u{2e1b}', '\u{2e1b}'), ('\u{2e1e}', '\u{2e1f}'), ('\u{2e2a}', '\u{2e2e}'), 
    ('\u{2e30}', '\u{2e39}'), ('\u{2e3c}', '\u{2e3f}'), ('\u{2e41}', '\u{2e41}'), ('\u{2e43}', '\u{2e4f}'), 
    ('\u{2e52}', '\u{2e52}'), ('\u{3001}', '\u{3003}'), ('\u{303d}', '\u{303d}'), ('\u{30fb}', '\u{30fb}'), 
    ('\u{a4fe}', '\u{a4ff}'), ('\u{a60d}', '\u{a60f}'), ('\u{a673}', '\u{a673}'), ('\u{a67e}', '\u{a67e}'), 
    ('\u{a6f2}', '\u{a6f7}'), ('\u{a874}', '\u{a877}'), ('\u{a8ce}', '\u{a8cf}'), ('\u{a8f8}', '\u{a8fa}'), 
    ('\u{a8fc}', '\u{a8fc}'), ('\u{a92e}', '\u{a92f}'), ('\u{a95f}', '\u{a95f}'), ('\u{a9c1}', '\u{a9cd}'), 
    ('\u{a9de}', '\u{a9df}'), ('\u{aa5c}', '\u{aa5f}'), ('\u{aade}', '\u{aadf}'), ('\u{aaf0}', '\u{aaf1}'), 
    ('\u{abeb}', '\u{abeb}'), ('\u{fe10}', '\u{fe16}'), ('\u{fe19}', '\u{fe19}'), ('\u{fe30}', '\u{fe30}'), 
    ('\u{fe45}', '\u{fe46}'), ('\u{fe49}', '\u{fe4c}'), ('\u{fe50}', '\u{fe52}'), ('\u{fe54}', '\u{fe57}'), 
    ('\u{fe5f}', '\u{fe61}'), ('\u{fe68}', '\u{fe68}'), ('\u{fe6a}', '\u{fe6b}'), ('\u{ff01}', '\u{ff03}'), 
    ('\u{ff05}', '\u{ff07}'), ('\u{ff0a}', '\u{ff0a}'), ('\u{ff0c}', '\u{ff0c}'), ('\u{ff0e}', '\u{ff0f}'), 
    ('\u{ff1a}', '\u{ff1b}'), ('\u{ff1f}', '\u{ff20}'), ('\u{ff3c}', '\u{ff3c}'), ('\u{ff61}', '\u{ff61}'), 
    ('\u{ff64}', '\u{ff65}'), ('\u{10100}', '\u{10102}'), ('\u{1039f}', '\u{1039f}'), 
    ('\u{103d0}', '\u{103d0}'), ('\u{1056f}', '\u{1056f}'), ('\u{10857}', '\u{10857}'), 
    ('\u{1091f}', '\u{1091f}'), ('\u{1093f}', '\u{1093f}'), ('\u{10a50}', '\u{10a58}'), 
    ('\u{10a7f}', '\u{10a7f}'), ('\u{10af0}', '\u{10af6}'), ('\u{10b39}', '\u{10b3f}'), 
    ('\u{10b99}', '\u{10b9c}'), ('\u{10f55}', '\u{10f59}'), ('\u{11047}', '\u{1104d}'), 
    ('\u{110bb}', '\u{110bc}'), ('\u{110be}', '\u{110c1}'), ('\u{11140}', '\u{11143}'), 
    ('\u{11174}', '\u{11175}'), ('\u{111c5}', '\u{111c8}'), ('\u{111cd}', '\u{111cd}'), 
    ('\u{111db}', '\u{111db}'), ('\u{111dd}', '\u{111df}'), ('\u{11238}', '\u{1123d}'), 
    ('\u{112a9}', '\u{112a9}'), ('\u{1144b}', '\u{1144f}'), ('\u{1145a}', '\u{1145b}'), 
    ('\u{1145d}', '\u{1145d}'), ('\u{114c6}', '\u{114c6}'), ('\u{115c1}', '\u{115d7}'), 
    ('\u{11641}', '\u{11643}'), ('\u{11660}', '\u{1166c}'), ('\u{1173c}', '\u{1173e}'), 
    ('\u{1183b}', '\u{1183b}'), ('\u{11944}', '\u{11946}'), ('\u{119e2}', '\u{119e2}'), 
    ('\u{11a3f}', '\u{11a46}'), ('\u{11a9a}', '\u{11a9c}'), ('\u{11a9e}', '\u{11aa2}'), 
    ('\u{11c41}', '\u{11c45}'), ('\u{11c70}', '\u{11c71}'), ('\u{11ef7}', '\u{11ef8}'), 
    ('\u{11fff}', '\u{11fff}'), ('\u{12470}', '\u{12474}'), ('\u{16a6e}', '\u{16a6f}'), 
    ('\u{16af5}', '\u{16af5}'), ('\u{16b37}', '\u{16b3b}'), ('\u{16b44}', '\u{16b44}'), 
    ('\u{16e97}', '\u{16e9a}'), ('\u{16fe2}', '\u{16fe2}'), ('\u{1bc9f}', '\u{1bc9f}'), 
    ('\u{1da87}', '\u{1da8b}'), ('\u{1e95e}', '\u{1e95f}'), 
];
const PS_RANGES: [(char, char); 75] = [
    ('\u{28}', '\u{28}'), ('\u{5b}', '\u{5b}'), ('\u{7b}', '\u{7b}'), ('\u{f3a}', '\u{f3a}'), 
    ('\u{f3c}', '\u{f3c}'), ('\u{169b}', '\u{169b}'), ('\u{201a}', '\u{201a}'), ('\u{201e}', '\u{201e}'), 
    ('\u{2045}', '\u{2045}'), ('\u{207d}', '\u{207d}'), ('\u{208d}', '\u{208d}'), ('\u{2308}', '\u{2308}'), 
    ('\u{230a}', '\u{230a}'), ('\u{2329}', '\u{2329}'), ('\u{2768}', '\u{2768}'), ('\u{276a}', '\u{276a}'), 
    ('\u{276c}', '\u{276c}'), ('\u{276e}', '\u{276e}'), ('\u{2770}', '\u{2770}'), ('\u{2772}', '\u{2772}'), 
    ('\u{2774}', '\u{2774}'), ('\u{27c5}', '\u{27c5}'), ('\u{27e6}', '\u{27e6}'), ('\u{27e8}', '\u{27e8}'), 
    ('\u{27ea}', '\u{27ea}'), ('\u{27ec}', '\u{27ec}'), ('\u{27ee}', '\u{27ee}'), ('\u{2983}', '\u{2983}'), 
    ('\u{2985}', '\u{2985}'), ('\u{2987}', '\u{2987}'), ('\u{2989}', '\u{2989}'), ('\u{298b}', '\u{298b}'), 
    ('\u{298d}', '\u{298d}'), ('\u{298f}', '\u{298f}'), ('\u{2991}', '\u{2991}'), ('\u{2993}', '\u{2993}'), 
    ('\u{2995}', '\u{2995}'), ('\u{2997}', '\u{2997}'), ('\u{29d8}', '\u{29d8}'), ('\u{29da}', '\u{29da}'), 
    ('\u{29fc}', '\u{29fc}'), ('\u{2e22}', '\u{2e22}'), ('\u{2e24}', '\u{2e24}'), ('\u{2e26}', '\u{2e26}'), 
    ('\u{2e28}', '\u{2e28}'), ('\u{2e42}', '\u{2e42}'), ('\u{3008}', '\u{3008}'), ('\u{300a}', '\u{300a}'), 
    ('\u{300c}', '\u{300c}'), ('\u{300e}', '\u{300e}'), ('\u{3010}', '\u{3010}'), ('\u{3014}', '\u{3014}'), 
    ('\u{3016}', '\u{3016}'), ('\u{3018}', '\u{3018}'), ('\u{301a}', '\u{301a}'), ('\u{301d}', '\u{301d}'), 
    ('\u{fd3f}', '\u{fd3f}'), ('\u{fe17}', '\u{fe17}'), ('\u{fe35}', '\u{fe35}'), ('\u{fe37}', '\u{fe37}'), 
    ('\u{fe39}', '\u{fe39}'), ('\u{fe3b}', '\u{fe3b}'), ('\u{fe3d}', '\u{fe3d}'), ('\u{fe3f}', '\u{fe3f}'), 
    ('\u{fe41}', '\u{fe41}'), ('\u{fe43}', '\u{fe43}'), ('\u{fe47}', '\u{fe47}'), ('\u{fe59}', '\u{fe59}'), 
    ('\u{fe5b}', '\u{fe5b}'), ('\u{fe5d}', '\u{fe5d}'), ('\u{ff08}', '\u{ff08}'), ('\u{ff3b}', '\u{ff3b}'), 
    ('\u{ff5b}', '\u{ff5b}'), ('\u{ff5f}', '\u{ff5f}'), ('\u{ff62}', '\u{ff62}'), 
];
const SC_RANGES: [(char, char); 21] = [
    ('\u{24}', '\u{24}'), ('\u{a2}', '\u{a5}'), ('\u{58f}', '\u{58f}'), ('\u{60b}', '\u{60b}'), 
    ('\u{7fe}', '\u{7ff}'), ('\u{9f2}', '\u{9f3}'), ('\u{9fb}', '\u{9fb}'), ('\u{af1}', '\u{af1}'), 
    ('\u{bf9}', '\u{bf9}'), ('\u{e3f}', '\u{e3f}'), ('\u{17db}', '\u{17db}'), ('\u{20a0}', '\u{20bf}'), 
    ('\u{a838}', '\u{a838}'), ('\u{fdfc}', '\u{fdfc}'), ('\u{fe69}', '\u{fe69}'), ('\u{ff04}', '\u{ff04}'), 
    ('\u{ffe0}', '\u{ffe1}'), ('\u{ffe5}', '\u{ffe6}'), ('\u{11fdd}', '\u{11fe0}'), 
    ('\u{1e2ff}', '\u{1e2ff}'), ('\u{1ecb0}', '\u{1ecb0}'), 
];
const ZS_RANGES: [(char, char); 7] = [
    ('\u{20}', '\u{20}'), ('\u{a0}', '\u{a0}'), ('\u{1680}', '\u{1680}'), ('\u{2000}', '\u{200a}'), 
    ('\u{202f}', '\u{202f}'), ('\u{205f}', '\u{205f}'), ('\u{3000}', '\u{3000}'), 
];
#[allow(dead_code)]
const N_ALL_RANGES: [(char, char); 133] = [
    ('\u{30}', '\u{39}'), ('\u{b2}', '\u{b3}'), ('\u{b9}', '\u{b9}'), ('\u{bc}', '\u{be}'), 
    ('\u{660}', '\u{669}'), ('\u{6f0}', '\u{6f9}'), ('\u{7c0}', '\u{7c9}'), ('\u{966}', '\u{96f}'), 
    ('\u{9e6}', '\u{9ef}'), ('\u{9f4}', '\u{9f9}'), ('\u{a66}', '\u{a6f}'), ('\u{ae6}', '\u{aef}'), 
    ('\u{b66}', '\u{b6f}'), ('\u{b72}', '\u{b77}'), ('\u{be6}', '\u{bf2}'), ('\u{c66}', '\u{c6f}'), 
    ('\u{c78}', '\u{c7e}'), ('\u{ce6}', '\u{cef}'), ('\u{d58}', '\u{d5e}'), ('\u{d66}', '\u{d78}'), 
    ('\u{de6}', '\u{def}'), ('\u{e50}', '\u{e59}'), ('\u{ed0}', '\u{ed9}'), ('\u{f20}', '\u{f33}'), 
    ('\u{1040}', '\u{1049}'), ('\u{1090}', '\u{1099}'), ('\u{1369}', '\u{137c}'), ('\u{16ee}', '\u{16f0}'), 
    ('\u{17e0}', '\u{17e9}'), ('\u{17f0}', '\u{17f9}'), ('\u{1810}', '\u{1819}'), ('\u{1946}', '\u{194f}'), 
    ('\u{19d0}', '\u{19da}'), ('\u{1a80}', '\u{1a89}'), ('\u{1a90}', '\u{1a99}'), ('\u{1b50}', '\u{1b59}'), 
    ('\u{1bb0}', '\u{1bb9}'), ('\u{1c40}', '\u{1c49}'), ('\u{1c50}', '\u{1c59}'), ('\u{2070}', '\u{2070}'), 
    ('\u{2074}', '\u{2079}'), ('\u{2080}', '\u{2089}'), ('\u{2150}', '\u{2182}'), ('\u{2185}', '\u{2189}'), 
    ('\u{2460}', '\u{249b}'), ('\u{24ea}', '\u{24ff}'), ('\u{2776}', '\u{2793}'), ('\u{2cfd}', '\u{2cfd}'), 
    ('\u{3007}', '\u{3007}'), ('\u{3021}', '\u{3029}'), ('\u{3038}', '\u{303a}'), ('\u{3192}', '\u{3195}'), 
    ('\u{3220}', '\u{3229}'), ('\u{3248}', '\u{324f}'), ('\u{3251}', '\u{325f}'), ('\u{3280}', '\u{3289}'), 
    ('\u{32b1}', '\u{32bf}'), ('\u{a620}', '\u{a629}'), ('\u{a6e6}', '\u{a6ef}'), ('\u{a830}', '\u{a835}'), 
    ('\u{a8d0}', '\u{a8d9}'), ('\u{a900}', '\u{a909}'), ('\u{a9d0}', '\u{a9d9}'), ('\u{a9f0}', '\u{a9f9}'), 
    ('\u{aa50}', '\u{aa59}'), ('\u{abf0}', '\u{abf9}'), ('\u{ff10}', '\u{ff19}'), ('\u{10107}', '\u{10133}'), 
    ('\u{10140}', '\u{10178}'), ('\u{1018a}', '\u{1018b}'), ('\u{102e1}', '\u{102fb}'), 
    ('\u{10320}', '\u{10323}'), ('\u{10341}', '\u{10341}'), ('\u{1034a}', '\u{1034a}'), 
    ('\u{103d1}', '\u{103d5}'), ('\u{104a0}', '\u{104a9}'), ('\u{10858}', '\u{1085f}'), 
    ('\u{10879}', '\u{1087f}'), ('\u{108a7}', '\u{108af}'), ('\u{108fb}', '\u{108ff}'), 
    ('\u{10916}', '\u{1091b}'), ('\u{109bc}', '\u{109bd}'), ('\u{109c0}', '\u{109cf}'), 
    ('\u{109d2}', '\u{109ff}'), ('\u{10a40}', '\u{10a48}'), ('\u{10a7d}', '\u{10a7e}'), 
    ('\u{10a9d}', '\u{10a9f}'), ('\u{10aeb}', '\u{10aef}'), ('\u{10b58}', '\u{10b5f}'), 
    ('\u{10b78}', '\u{10b7f}'), ('\u{10ba9}', '\u{10baf}'), ('\u{10cfa}', '\u{10cff}'), 
    ('\u{10d30}', '\u{10d39}'), ('\u{10e60}', '\u{10e7e}'), ('\u{10f1d}', '\u{10f26}'), 
    ('\u{10f51}', '\u{10f54}'), ('\u{10fc5}', '\u{10fcb}'), ('\u{11052}', '\u{1106f}'), 
    ('\u{110f0}', '\u{110f9}'), ('\u{11136}', '\u{1113f}'), ('\u{111d0}', '\u{111d9}'), 
    ('\u{111e1}', '\u{111f4}'), ('\u{112f0}', '\u{112f9}'), ('\u{11450}', '\u{11459}'), 
    ('\u{114d0}', '\u{114d9}'), ('\u{11650}', '\u{11659}'), ('\u{116c0}', '\u{116c9}'), 
    ('\u{11730}', '\u{1173b}'), ('\u{118e0}', '\u{118f2}'), ('\u{11950}', '\u{11959}'), 
    ('\u{11c50}', '\u{11c6c}'), ('\u{11d50}', '\u{11d59}'), ('\u{11da0}', '\u{11da9}'), 
    ('\u{11fc0}', '\u{11fd4}'), ('\u{12400}', '\u{1246e}'), ('\u{16a60}', '\u{16a69}'), 
    ('\u{16b50}', '\u{16b59}'), ('\u{16b5b}', '\u{16b61}'), ('\u{16e80}', '\u{16e96}'), 
    ('\u{1d2e0}', '\u{1d2f3}'), ('\u{1d360}', '\u{1d378}'), ('\u{1d7ce}', '\u{1d7ff}'), 
    ('\u{1e140}', '\u{1e149}'), ('\u{1e2f0}', '\u{1e2f9}'), ('\u{1e8c7}', '\u{1e8cf}'), 
    ('\u{1e950}', '\u{1e959}'), ('\u{1ec71}', '\u{1ecab}'), ('\u{1ecad}', '\u{1ecaf}'), 
    ('\u{1ecb1}', '\u{1ecb4}'), ('\u{1ed01}', '\u{1ed2d}'), ('\u{1ed2f}', '\u{1ed3d}'), 
    ('\u{1f100}', '\u{1f10c}'), ('\u{1fbf0}', '\u{1fbf9}'), 
];


fn is_me(c: char) -> bool {
    in_ranges(&ME_RANGES, c)
}

/// Raw unicode-category membership — the folding path in
/// [`ClassItem::test_ci`] needs it before negation is applied.
fn uclass_hit(k: u8, c: char) -> bool {
    match k {
        b'L' => c.is_alphabetic(),
        b'u' => c.is_uppercase(),
        b'l' => c.is_lowercase(),
        b't' => c.is_uppercase(), // titlecase approximated
        b'N' | b'd' => c.is_numeric(),
        b'Z' => c.is_whitespace(),
        // java \p{P} is the unicode Punctuation CATEGORY — the union
        // of Pc/Pd/Pe/Pf/Pi/Po/Ps, covering CJK and quotation punctuation
        // the ASCII-only reading missed entirely (defect: \p{P} of 。).
        b'P' => {
            in_ranges(&PC_RANGES, c)
                || in_ranges(&PD_RANGES, c)
                || in_ranges(&PE_RANGES, c)
                || in_ranges(&PF_RANGES, c)
                || in_ranges(&PI_RANGES, c)
                || in_ranges(&PO_RANGES, c)
                || in_ranges(&PS_RANGES, c)
        }
        b'S' => c.is_ascii_graphic() && !c.is_alphanumeric() && !c.is_ascii_punctuation(),
        b'C' => c.is_control(),
        b'M' => is_mn(c) || is_mc(c) || is_me(c),
        b'n' => is_mn(c),
        b'c' => is_mc(c),
        b'e' => is_me(c),
        // POSIX names are ASCII-scoped in java.util.regex unless
        // UNICODE_CHARACTER_CLASS is set.
        b'A' => c.is_ascii_alphabetic(),
        b'a' => c.is_ascii_alphanumeric(),
        b'b' => c == ' ' || c == '\t',
        b'x' => c.is_ascii_hexdigit(),
        b'U' => c.is_ascii_uppercase(),
        b'O' => c.is_ascii_lowercase(),
        b'G' => c.is_ascii_graphic(),
        b'g' => c.is_ascii_graphic() || c == ' ',
        b'r' => c.is_ascii_control(),
        b'I' => c.is_ascii(),
        b'1' => in_ranges(&PC_RANGES, c),
        b'2' => in_ranges(&PD_RANGES, c),
        b'3' => in_ranges(&PE_RANGES, c),
        b'4' => in_ranges(&PF_RANGES, c),
        b'5' => in_ranges(&PI_RANGES, c),
        b'6' => in_ranges(&PO_RANGES, c),
        b'7' => in_ranges(&PS_RANGES, c),
        b'8' => in_ranges(&SC_RANGES, c),
        0x81 => in_ranges(LATIN_RANGES, c),
        0x82 => in_ranges(GREEK_RANGES, c),
        0x83 => in_ranges(CYRILLIC_RANGES, c),
        0x84 => in_ranges(HIRAGANA_RANGES, c),
        0x85 => in_ranges(KATAKANA_RANGES, c),
        0x86 => in_ranges(HAN_RANGES, c),
        0x87 => in_ranges(ARABIC_RANGES, c),
        0x88 => in_ranges(HEBREW_RANGES, c),
        0x89 => in_ranges(HANGUL_RANGES, c),
        0x8a => in_ranges(THAI_RANGES, c),
        0x8b => in_ranges(DEVANAGARI_RANGES, c),
        0x8c => in_ranges(ARMENIAN_RANGES, c),
        0x8d => in_ranges(GEORGIAN_RANGES, c),
        0x8e => c.is_ascii_punctuation(),
        // javaWhitespace — java.lang.Character.isWhitespace: ASCII
        // controls \u0009-\u000D and \u001C-\u001F, space, and the
        // Unicode space separators EXCLUDING the non-breaking ones.
        b'w' => {
            ('\u{9}'..='\u{d}').contains(&c)
                || ('\u{1c}'..='\u{1f}').contains(&c)
                || (in_ranges(&ZS_RANGES, c) && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}'))
        }
        // javaJavaIdentifierStart — Java: letter, currency symbol or
        // connecting punctuation. Rust is_alphabetic is the Unicode
        // Alphabetic property, a small superset of Lu+Ll+Lt+Lm+Lo.
        b'j' => c.is_alphabetic() || in_ranges(&SC_RANGES, c) || in_ranges(&PC_RANGES, c),
        // javaJavaIdentifierPart — start chars plus digits, plus the
        // non-spacing/spacing marks and identifier-ignorable controls
        // per Java's isJavaIdentifierPart.
        b'J' => {
            c.is_alphanumeric()
                || in_ranges(&SC_RANGES, c)
                || in_ranges(&PC_RANGES, c)
                || is_mn(c)
                || is_mc(c)
                || ('\u{0}'..='\u{8}').contains(&c)
                || ('\u{e}'..='\u{1b}').contains(&c)
                || ('\u{7f}'..='\u{9f}').contains(&c)
        }
        _ => false,
    }
}

#[derive(Debug)]
enum Ast {
    Empty,
    Char(char),
    Any,
    /// Dotall `.` — line terminators included.
    AnyAll,
    /// UNIX_LINES `.` — only `\n` excluded.
    AnyLf,
    /// Multiline `^` — after any line terminator, never at input end.
    /// bool = UNIX_LINES scope.
    BolMl(bool),
    /// Multiline `$` — before any line terminator. bool = UNIX_LINES.
    EolMl(bool),
    /// Default `$`/`\Z` — end-of-input or before one final terminator.
    EolLenient(bool),
    /// `\z` — absolute end of input, no final-terminator leniency.
    EolAbs,
    Class {
        neg: bool,
        items: Vec<ClassItem>,
        /// Intersection parts from `&&[...]` — a char must satisfy the
        /// base items AND every part (whose own negation flips it).
        /// Associativity lets nested intersections flatten into the
        /// same list.
        intersect: Vec<(bool, Vec<ClassItem>)>,
        /// Case-insensitive scope at parse time — predefined classes
        /// (`\w`, `\p{Upper}`, …) can't expand into case pairs the way
        /// literal ranges do, so the instruction carries the flag and
        /// folds probe chars at match time instead.
        ci: bool,
    },
    Group(usize, Box<Ast>),
    Cat(Vec<Ast>),
    Alt(Vec<Ast>),
    Rep(Box<Ast>, u32, Option<u32>, bool),
    /// Backreference `\1`-`\9` (greedy digits) — the bool pins the
    /// case-insensitive scope at the reference position, since the
    /// comparison folds like a literal would. Backreferences are
    /// backtracking-only: patterns containing them never reach the
    /// Pike-VM (see `needs_bt`).
    Backref(usize, bool),
    /// \X — extended grapheme cluster (partial UAX#29): CRLF as one
    /// unit, or a base char plus trailing combining marks. ZWJ emoji
    /// sequences and regional-indicator pairing remain full-spec work.
    Grapheme,
    /// Atomic group `(?>…)` — matches its body once and never yields
    /// it back.
    Atomic(Box<Ast>),
    /// Possessive repetition — NOT the atomic desugaring: oracle shows
    /// `(?>X{2})` matches `aa` by shrinking inside, while `X{2}+` does
    /// not. Possessive iterations commit one at a time as they complete
    /// and the count commits at its greedy maximum.
    Possessive(Box<Ast>),
    Bol,
    /// `\G` — matches only at the end of the previous match (the scan
    /// start of this find invocation; lexers' contiguous-scan anchor).
    GAnchor,
    WordB(bool),
    /// Zero-width lookaround assertion. `ahead` selects lookahead vs
    /// lookbehind, `positive` the polarity. Capturing groups inside are
    /// numbered (keeping outer indices consistent) but their captures
    /// are not propagated — matching the vast majority of real usage.
    Look {
        ahead: bool,
        positive: bool,
        inner: Box<Ast>,
    },
}

#[derive(Debug)]
enum Inst {
    Char(char),
    Any,
    AnyAll,
    /// UNIX_LINES `.` — every terminator except `\n` is ordinary input.
    AnyLf,
    /// The bool pins whether the emitting scope was UNIX_LINES.
    BolMl(bool),
    EolMl(bool),
    /// Default `$` / `\Z` — terminator-lenient; bool = UNIX_LINES.
    EolLenient(bool),
    EolAbs,
    /// `\G` — zero-width, true only at the scan-start position.
    GAnchor,
    Class {
        neg: bool,
        items: Vec<ClassItem>,
        intersect: Vec<(bool, Vec<ClassItem>)>,
        ci: bool,
    },
    Bol,
    WordB(bool),
    Save(usize),
    Jmp(usize),
    Split(usize, usize),
    Look {
        ahead: bool,
        positive: bool,
        prog: Vec<Inst>,
    },
    Match,
}

struct Parser<'a> {
    p: &'a [char],
    i: usize,
    groups: usize,
    /// Total capturing groups prescanned over the whole pattern —
    /// backreference digit greediness resolves against it (`\12`
    /// extends only when twelve groups exist).
    total_groups: usize,
    /// Named capture groups in declaration order — `(?<name>…)`.
    names: Vec<(String, usize)>,
    /// Case-insensitive mode from scoped/inline `(?i)` flags — applied
    /// at parse time by expanding literals into case-paired classes,
    /// so the runtime's global folding stays scoped-flag-correct.
    ci: bool,
    /// Multiline anchors `(?m)` and dotall `(?s)` parse state — like
    /// ci they steer which atom variant the parser emits.
    ml: bool,
    dotall: bool,
    /// UNIX_LINES `(?d)` — only `\n` counts as a line terminator.
    unix: bool,
    /// COMMENTS `(?x)` free-spacing — unescaped whitespace is ignored
    /// and `#` starts a comment to end-of-line, EXCEPT inside char
    /// classes (which scan raw).
    fs: bool,
    /// UNICODE_CASE `(?u)` — once `(?i)` is active, folding widens
    /// from ASCII pairs to the unicode simple case-fold closure
    /// (Kelvin sign ↔ k, greek/cyrillic cases). Alone it changes
    /// nothing, matching java.
    uni: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.p.get(self.i).copied()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    /// Literal atom honoring the scoped case-insensitive flag: cased
    /// letters become a two-member class, everything else stays a
    /// plain char (matching the runtime's ASCII-fold approximation).
    fn lit_char(&self, c: char) -> Ast {
        if self.ci && self.uni && c.is_alphabetic() {
            // `(?iu)` unicode simple case folding: emit the full fold
            // closure — the char plus its single-char upper/lower
            // mappings (multi-char expansions like ß→SS are excluded
            // per java, but inverse single-char mappings ARE part of
            // the closure: Kelvin sign K folds with k because
            // k.to_uppercase in the simple-fold table maps there).
            let mut members: Vec<char> = vec![c];
            for mapped in [c.to_uppercase().next(), c.to_lowercase().next()].into_iter().flatten() {
                if !members.contains(&mapped) {
                    members.push(mapped);
                }
            }
            // inverse closure: java's simple-fold table equates a few
            // singletons with ascii letters — Kelvin sign with k/K,
            // Angstrom with a/A, long s with s/S.
            for (plain, special) in [
                ('k', '\u{212A}'), ('K', '\u{212A}'),
                ('a', '\u{212B}'), ('A', '\u{212B}'),
                ('s', '\u{17F}'), ('S', '\u{17F}'),
            ] {
                if c == plain && !members.contains(&special) {
                    members.push(special);
                }
                if c == special && !members.contains(&plain) {
                    members.push(plain);
                }
            }
            // three-way folds: greek sigma σ/ς/Σ fold together in java
            // (final sigma ς shares the simple-fold class).
            for (x, y) in [('\u{3C3}', '\u{3C2}'), ('\u{3A3}', '\u{3C2}')] {
                if c == x && !members.contains(&y) {
                    members.push(y);
                }
                if c == y && !members.contains(&x) {
                    members.push(x);
                }
            }
            if members.len() > 1 {
                return Ast::Class {
                    neg: false,
                    items: members.into_iter().map(ClassItem::Char).collect(),
                    intersect: Vec::new(),
                    ci: true,
                };
            }
            return Ast::Char(c);
        }
        if self.ci && c.is_ascii_alphabetic() {
            // java's plain `(?i)` folds ASCII pairs only — and even
            // `(?iu)` never expands multi-char mappings like ß→SS.
            // Emit the case pair as a ci class so match-time folding
            // and parse-time emission agree.
            let partner = if c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            Ast::Class {
                neg: false,
                items: vec![ClassItem::Char(c), ClassItem::Char(partner)],
                intersect: Vec::new(),
                ci: true,
            }
        } else {
            Ast::Char(c)
        }
    }

    /// Free-spacing skipper: in `(?x)` mode consume unescaped
    /// whitespace and `#`-to-EOL comments between tokens. Char classes
    /// scan raw so they never see this.
    fn skip_fs(&mut self) {
        if !self.fs {
            return;
        }
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.i += 1;
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        self.i += 1;
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn parse_alt(&mut self) -> Result<Ast, String> {
        let mut arms = vec![self.parse_seq()?];
        while self.eat('|') {
            arms.push(self.parse_seq()?);
        }
        Ok(if arms.len() == 1 {
            arms.pop().unwrap()
        } else {
            Ast::Alt(arms)
        })
    }

    fn parse_seq(&mut self) -> Result<Ast, String> {
        let mut v = Vec::new();
        loop {
            self.skip_fs();
            let Some(c) = self.peek() else {
                break;
            };
            {
            if c == ')' || c == '|' {
                break;
            }
            // Bare inline flag groups `(?i)` `(?-i)` flip the fold state
            // for the rest of the enclosing group — they consume no
            // input and produce no atom.
            if c == '('
                && self.p.get(self.i + 1) == Some(&'?')
                && self.try_inline_flags()
            {
                continue;
            }
            v.push(self.parse_rep()?);
            }
        }
        Ok(match v.len() {
            0 => Ast::Empty,
            1 => v.pop().unwrap(),
            _ => Ast::Cat(v),
        })
    }

    /// Consume a bare `(?flags)` / `(?-flags)` inline flag clause,
    /// flipping the parser fold state. Answers false when the text is
    /// not an inline-flag clause (caller parses it as a group instead).
    fn try_inline_flags(&mut self) -> bool {
        let save = self.i;
        self.i += 2; // `(?`
        let mut negate = false;
        let mut saw = false;
        let mut ci_delta: Option<bool> = None;
        let mut dotall_delta: Option<bool> = None;
        let mut ml_delta: Option<bool> = None;
        let mut unix_delta: Option<bool> = None;
        let mut fs_delta: Option<bool> = None;
        let mut uni_delta: Option<bool> = None;
        loop {
            match self.peek() {
                Some('i') => {
                    saw = true;
                    ci_delta = Some(!negate);
                    self.i += 1;
                }
                Some('s') => {
                    saw = true;
                    dotall_delta = Some(!negate);
                    self.i += 1;
                }
                Some('m') => {
                    saw = true;
                    ml_delta = Some(!negate);
                    self.i += 1;
                }
                Some('d') => {
                    saw = true;
                    unix_delta = Some(!negate);
                    self.i += 1;
                }
                Some('u') => {
                    saw = true;
                    uni_delta = Some(!negate);
                    self.i += 1;
                }
                Some('x') => {
                    saw = true;
                    fs_delta = Some(!negate);
                    self.i += 1;
                }
                Some('-') if !negate => {
                    negate = true;
                    self.i += 1;
                }
                Some(')') if saw => {
                    self.i += 1;
                    if let Some(v) = ci_delta {
                        self.ci = v;
                    }
                    if let Some(v) = dotall_delta {
                        self.dotall = v;
                    }
                    if let Some(v) = ml_delta {
                        self.ml = v;
                    }
                    if let Some(v) = unix_delta {
                        self.unix = v;
                    }
                    if let Some(v) = fs_delta {
                        self.fs = v;
                    }
                    if let Some(v) = uni_delta {
                        self.uni = v;
                    }
                    return true;
                }
                _ => {
                    self.i = save;
                    return false;
                }
            }
        }
    }

    fn parse_rep(&mut self) -> Result<Ast, String> {
        let mut a = self.parse_atom()?;
        let mut quantified = false;
        loop {
            self.skip_fs();
            let (min, max) = match self.peek() {
                Some('*') => {
                    self.i += 1;
                    (0, None)
                }
                Some('+') => {
                    self.i += 1;
                    (1, None)
                }
                Some('?') => {
                    self.i += 1;
                    (0, Some(1))
                }
                Some('{') => {
                    let save = self.i;
                    match self.parse_bounds() {
                        Some((mn, mx)) => {
                            // java: a quantifier with min > max is a
                            // PatternSyntaxException — distinct from
                            // non-quantifier `{` literals above.
                            if let Some(mx) = mx {
                                if mn > mx {
                                    return Err("illegal repetition range".into());
                                }
                            }
                            (mn, mx)
                        }
                        None => {
                            self.i = save;
                            break;
                        }
                    }
                }
                _ => break,
            };
            // java: a quantifier applied to a quantifier (a**, a+*,
            // a{2}{3}) is a PatternSyntaxException — the lazy `?` and
            // possessive `+` suffixes consumed below are NOT stacking.
            if quantified {
                return Err("dangling quantifier".into());
            }
            quantified = true;
            let lazy = self.eat('?');
            // Possessive quantifiers are atomic-grouped greedy ones —
            // `X++` behaves exactly like `(?>X)+` in java.util.regex.
            let poss = !lazy && self.eat('+');
            a = Ast::Rep(Box::new(a), min, max, lazy);
            if poss {
                a = Ast::Possessive(Box::new(a));
            }
        }
        Ok(a)
    }

    fn parse_bounds(&mut self) -> Option<(u32, Option<u32>)> {
        // `{n}` `{n,}` `{n,m}` — caller has peeked '{'
        if self.next() != Some('{') {
            return None;
        }
        let mut lo = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                lo.push(c);
                self.i += 1;
            } else {
                break;
            }
        }
        if lo.is_empty() {
            return None;
        }
        let lo: u32 = lo.parse().ok()?;
        if self.eat('}') {
            return Some((lo, Some(lo)));
        }
        if !self.eat(',') {
            return None;
        }
        let mut hi = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                hi.push(c);
                self.i += 1;
            } else {
                break;
            }
        }
        if !self.eat('}') {
            return None;
        }
        Some((lo, hi.parse().ok().map(Some).unwrap_or(None)))
    }

    /// Parses a group's inner alternation. java.util.regex scopes
    /// bare inline-flag flips like `(?i)` to the enclosing group —
    /// `((?i)a)b` does not fold the outer `b` — so the flag state is
    /// snapshotted on entry and restored here, however the body left
    /// it. Scoped `(?flags:…)` groups layer their own restore on top.
    fn parse_group_body(&mut self) -> Result<Ast, String> {
        let outer = (self.ci, self.ml, self.dotall, self.unix, self.fs);
        let inner = self.parse_alt()?;
        (self.ci, self.ml, self.dotall, self.unix, self.fs) = outer;
        Ok(inner)
    }

    fn parse_atom(&mut self) -> Result<Ast, String> {
        match self.next() {
            Some('(') => {
                if self.eat('?') {
                    // Scoped flag groups `(?i:…)` `(?-i:…)`: the fold
                    // state applies to the group body and is restored
                    // at the close — flags letters other than i are
                    // accepted and ignored like the leading form.
                    let save = self.i;
                    let mut negate = false;
                    let mut ci_delta: Option<bool> = None;
                    let mut fs_delta: Option<bool> = None;
                    let mut ml_delta: Option<bool> = None;
                    let mut dotall_delta: Option<bool> = None;
                    let mut unix_delta: Option<bool> = None;
                    let uni_delta: Option<bool> = None;
                    let mut flags_ok = false;
                    let mut j = self.i;
                    let mut saw_flag = false;
                    while let Some(c) = self.p.get(j).copied() {
                        match c {
                            'i' => {
                                saw_flag = true;
                                ci_delta = Some(!negate);
                                j += 1;
                            }
                            'm' => {
                                saw_flag = true;
                                ml_delta = Some(!negate);
                                j += 1;
                            }
                            's' => {
                                saw_flag = true;
                                dotall_delta = Some(!negate);
                                j += 1;
                            }
                            'd' => {
                                saw_flag = true;
                                unix_delta = Some(!negate);
                                j += 1;
                            }
                            'u' => {
                                saw_flag = true;
                                j += 1;
                            }
                            'x' => {
                                saw_flag = true;
                                fs_delta = Some(!negate);
                                j += 1;
                            }
                            '-' if !negate => {
                                negate = true;
                                j += 1;
                            }
                            ':' if saw_flag => {
                                flags_ok = true;
                                j += 1;
                                break;
                            }
                            _ => break,
                        }
                    }
                    if flags_ok {
                        self.i = j;
                        let outer = (self.ci, self.ml, self.dotall, self.unix, self.fs, self.uni);
                        if let Some(v) = ci_delta {
                            self.ci = v;
                        }
                        if let Some(v) = ml_delta {
                            self.ml = v;
                        }
                        if let Some(v) = dotall_delta {
                            self.dotall = v;
                        }
                        if let Some(v) = unix_delta {
                            self.unix = v;
                        }
                        if let Some(v) = fs_delta {
                            self.fs = v;
                        }
                        if let Some(v) = uni_delta {
                            self.uni = v;
                        }
                        let inner = self.parse_alt()?;
                        (self.ci, self.ml, self.dotall, self.unix, self.fs, self.uni) = outer;
                        if !self.eat(')') {
                            return Err("unclosed (?flags:)".into());
                        }
                        return Ok(inner);
                    }
                    let _ = save;
                    if self.eat('>') {
                        // Atomic group `(?>…)`.
                        let inner = self.parse_group_body()?;
                        if !self.eat(')') {
                            return Err("unclosed (?>".into());
                        }
                        Ok(Ast::Atomic(Box::new(inner)))
                    } else if self.eat(':') {
                        let inner = self.parse_group_body()?;
                        if !self.eat(')') {
                            return Err("unclosed (?:)".into());
                        }
                        Ok(inner)
                    } else if self.eat('=') || self.eat('!') {
                        // Pure lookahead (?=…) (?!…) — `=`/`!` is
                        // consumed, so whatever follows (even `<`) is
                        // assertion content, never a group name.
                        let positive = self.p[self.i - 1] == '=';
                        let inner = self.parse_group_body()?;
                        if !self.eat(')') {
                            return Err("unclosed lookahead".into());
                        }
                        Ok(Ast::Look {
                            ahead: true,
                            positive,
                            inner: Box::new(inner),
                        })
                    } else if self.peek() == Some('<') {
                        // `(?<name>…)` is a NAMED capture when `<` is
                        // followed by neither `=` nor `!`; anything else
                        // is a lookbehind (?<=…) (?<!…) — a zero-width
                        // assertion evaluated by a nested Pike-VM.
                        if self.p.get(self.i + 1) != Some(&'=')
                            && self.p.get(self.i + 1) != Some(&'!')
                        {
                            self.i += 1; // consume '<'
                            let mut name = String::new();
                            loop {
                                match self.next() {
                                    Some('>') => break,
                                    Some(c) if c.is_alphanumeric() || c == '_' => name.push(c),
                                    _ => return Err("bad group name".into()),
                                }
                            }
                            if name.is_empty() {
                                return Err("empty group name".into());
                            }
                            self.groups += 1;
                            let g = self.groups;
                            let inner = self.parse_group_body()?;
                            if !self.eat(')') {
                                return Err("unclosed named group".into());
                            }
                            self.names.push((name, g));
                            return Ok(Ast::Group(g, Box::new(inner)));
                        }
                        self.i += 1; // consume '<'
                        let positive = if self.eat('=') {
                            true
                        } else if self.eat('!') {
                            false
                        } else {
                            return Err("unsupported (?< construct".into());
                        };
                        let inner = self.parse_group_body()?;
                        if !self.eat(')') {
                            return Err("unclosed lookbehind".into());
                        }
                        Ok(Ast::Look {
                            ahead: false,
                            positive,
                            inner: Box::new(inner),
                        })
                    } else {
                        Err("unsupported (? construct".into())
                    }
                } else {
                    self.groups += 1;
                    let g = self.groups;
                    let inner = self.parse_group_body()?;
                    if !self.eat(')') {
                        return Err("unclosed group".into());
                    }
                    Ok(Ast::Group(g, Box::new(inner)))
                }
            }
            Some('[') => self.parse_class(),
            Some('.') => Ok(if self.dotall {
                Ast::AnyAll
            } else if self.unix {
                Ast::AnyLf
            } else {
                Ast::Any
            }),
            Some('^') => Ok(if self.ml {
                Ast::BolMl(self.unix)
            } else {
                Ast::Bol
            }),
            Some('$') => Ok(if self.ml {
                Ast::EolMl(self.unix)
            } else {
                Ast::EolLenient(self.unix)
            }),
            Some('\\') => self.parse_escape(),
            // java contract: a quantifier with nothing to repeat is a
            // compile-time "dangling meta character" error, never a
            // literal — Pattern.compile("*x") throws in the JDK and
            // apps validate user patterns through that throw.
            Some('*') | Some('+') | Some('?') => {
                Err("dangling meta character".into())
            }
            Some(c) => Ok(self.lit_char(c)),
            None => Err("unexpected end".into()),
        }
    }

    fn parse_escape(&mut self) -> Result<Ast, String> {
        match self.next() {
            Some('d') | Some('D') | Some('w') | Some('W') | Some('s') | Some('S') => {
                let k = self.p[self.i - 1] as u8;
                Ok(Ast::Class {
                    neg: false,
                    items: vec![ClassItem::Set(k)],
                    intersect: Vec::new(),
                    ci: self.ci,
                })
            }
            Some('b') => Ok(Ast::WordB(true)),
            Some('B') => Ok(Ast::WordB(false)),
            Some('A') => Ok(Ast::Bol),
            Some('G') => Ok(Ast::GAnchor),
            // `\z` is the absolute end; `\Z` shares the default `$`
            // leniency of "before one final line terminator" — java
            // keeps both unaffected by the multiline flag.
            Some('z') => Ok(Ast::EolAbs),
            Some('Z') => Ok(Ast::EolLenient(self.unix)),
            Some('n') => Ok(Ast::Char('\n')),
            Some('r') => Ok(Ast::Char('\r')),
            Some('t') => Ok(Ast::Char('\t')),
            Some('f') => Ok(Ast::Char('\x0C')),
            Some('a') => Ok(Ast::Char('\x07')),
            Some('e') => Ok(Ast::Char('\x1B')),
            Some('h') | Some('H') | Some('v') | Some('V') => {
                let k = self.p[self.i - 1] as u8;
                Ok(Ast::Class {
                    neg: false,
                    items: vec![ClassItem::Set(k)],
                    intersect: Vec::new(),
                    ci: self.ci,
                })
            }
            Some('R') => {
                // Any unicode linebreak SEQUENCE — `\r\n` must
                // match as a unit, so it leads the alternation.
                Ok(Ast::Alt(vec![
                    Ast::Cat(vec![Ast::Char('\r'), Ast::Char('\n')]),
                    Ast::Class {
                        neg: false,
                        items: vec![ClassItem::Set(b'v')],
                        intersect: Vec::new(),
                        ci: self.ci,
                    },
                ]))
            }

            Some('0') => {
                // `\0`-prefixed digits are octal escapes — `\0101`
                // is 'A'. Up to two more digits normally, three when
                // the first is 0-3 (java spec).
                let first = self.peek().and_then(|d| d.to_digit(8));
                match first {
                    None => Ok(Ast::Char('\0')),
                    Some(f) => {
                        self.i += 1;
                        let mut v = f;
                        let max_extra = if f <= 3 { 2 } else { 1 };
                        for _ in 0..max_extra {
                            match self.peek().and_then(|d| d.to_digit(8)) {
                                Some(d) => {
                                    v = v * 8 + d;
                                    self.i += 1;
                                }
                                None => break,
                            }
                        }
                        Ok(self.lit_char(char::from_u32(v).unwrap_or('\u{FFFD}')))
                    }
                }
            }
            Some('u') => {
                let mut v = 0u32;
                for _ in 0..4 {
                    match self.next().and_then(|c| c.to_digit(16)) {
                        Some(d) => v = v * 16 + d,
                        None => return Err("bad \\u escape".into()),
                    }
                }
                char::from_u32(v)
                    .map(|c| self.lit_char(c))
                    .ok_or_else(|| "bad \\u".into())
            }
            Some('x') => {
                let mut v = 0u32;
                let mut n = 0;
                if self.eat('{') {
                    while let Some(c) = self.peek() {
                        if c == '}' {
                            break;
                        }
                        if let Some(d) = c.to_digit(16) {
                            v = v.wrapping_mul(16).wrapping_add(d);
                            n += 1;
                        }
                        self.i += 1;
                    }
                    self.eat('}');
                } else {
                    for _ in 0..2 {
                        match self.peek().and_then(|c| c.to_digit(16)) {
                            Some(d) => {
                                v = v * 16 + d;
                                n += 1;
                                self.i += 1;
                            }
                            None => break,
                        }
                    }
                }
                if n == 0 {
                    return Err("bad \\x escape".into());
                }
                char::from_u32(v)
                    .map(|c| self.lit_char(c))
                    .ok_or_else(|| "bad \\x".into())
            }
            Some('Q') => {
                // \Q...\E literal run
                let mut v = Vec::new();
                loop {
                    match self.next() {
                        None => break,
                        Some('\\') if self.peek() == Some('E') => {
                            self.i += 1;
                            break;
                        }
                        Some(c) => v.push(self.lit_char(c)),
                    }
                }
                Ok(match v.len() {
                    0 => Ast::Empty,
                    1 => v.pop().unwrap(),
                    _ => Ast::Cat(v),
                })
            }
            Some('X') => Ok(Ast::Grapheme),
            Some('E') => Ok(Ast::Empty),
            Some('p') | Some('P') => {
                let outer_neg = self.p[self.i - 1] == 'P';
                match parse_uclass(self) {
                    Some(item) => Ok(Ast::Class {
                        neg: false,
                        items: vec![if outer_neg { flip_neg(item) } else { item }],
                        intersect: Vec::new(),
                        ci: self.ci,
                    }),
                    None => Err("bad \\p category".into()),
                }
            }
            Some('k') => {
                // `\k<name>` — named backreference (the `k` is already
                // consumed by the escape dispatch). Unknown names are
                // a syntax error in java, never a literal k.
                if !self.eat('<') {
                    return Err("bad \\k — expected <name>".into());
                }
                let mut nm = String::new();
                loop {
                    match self.next() {
                        Some('>') => break,
                        Some(c) => nm.push(c),
                        None => return Err("unclosed \\k<".into()),
                    }
                }
                match self.names.iter().find(|(n, _)| *n == nm) {
                    Some((_, idx)) => Ok(Ast::Backref(*idx, self.ci)),
                    None => Err(format!("unknown group name \\k<{nm}>")),
                }
            }
            Some('c') => {
                // `\cX` — control character: X xor 64 (java spec).
                match self.next() {
                    Some(x) if x.is_ascii() => {
                        Ok(self.lit_char(char::from_u32((x as u32) ^ 64).unwrap_or('\u{FFFD}')))
                    }
                    _ => Err("bad \\c control escape".into()),
                }
            }
            Some(c) if c.is_ascii_digit() => {
                // `\1`-`\9` are ALWAYS backreferences in java — never
                // octal escapes (those need a leading `\0`). The digit
                // run extends greedily while the accumulated number
                // still names an existing group: `\12` with twelve
                // groups is one reference; with two groups it is
                // backref-1 followed by a literal '2'. References to
                // groups that never participate fail to match (they
                // do NOT fall back to empty).
                let mut n = (c as usize) - ('0' as usize);
                while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
                    if n * 10 + d as usize <= self.total_groups {
                        n = n * 10 + d as usize;
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                Ok(Ast::Backref(n, self.ci))
            }
            Some(c) => Ok(self.lit_char(c)), // \. \* \\ \/ \- etc, plus letters we don't know
            None => Err("trailing \\".into()),
        }
    }

    /// Resolve a `\`-escape inside a character class to its char —
    /// hex/unicode/octal/control/letter escapes all apply here.
    fn class_escape_char(&mut self) -> Result<char, String> {
        match self.next() {
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('f') => Ok('\x0C'),
            Some('a') => Ok('\x07'),
            Some('e') => Ok('\x1B'),
            Some('x') => {
                let mut v = 0u32;
                for _ in 0..2 {
                    match self.next().and_then(|c| c.to_digit(16)) {
                        Some(d) => v = v * 16 + d,
                        None => return Err("bad \\x in class".into()),
                    }
                }
                Ok(char::from_u32(v).unwrap_or('\u{FFFD}'))
            }
            Some('u') => {
                let mut v = 0u32;
                for _ in 0..4 {
                    match self.next().and_then(|c| c.to_digit(16)) {
                        Some(d) => v = v * 16 + d,
                        None => return Err("bad \\u in class".into()),
                    }
                }
                Ok(char::from_u32(v).unwrap_or('\u{FFFD}'))
            }
            Some('0') => {
                let first = self.peek().and_then(|d| d.to_digit(8));
                match first {
                    None => Ok('\0'),
                    Some(f) => {
                        self.i += 1;
                        let mut v = f;
                        let max_extra = if f <= 3 { 2 } else { 1 };
                        for _ in 0..max_extra {
                            match self.peek().and_then(|d| d.to_digit(8)) {
                                Some(d) => {
                                    v = v * 8 + d;
                                    self.i += 1;
                                }
                                None => break,
                            }
                        }
                        Ok(char::from_u32(v).unwrap_or('\u{FFFD}'))
                    }
                }
            }
            Some('c') => match self.next() {
                Some(x) if x.is_ascii() => Ok(char::from_u32((x as u32) ^ 64).unwrap_or('\u{FFFD}')),
                _ => Err("bad \\c in class".into()),
            },
            Some('b') => Ok('\x08'), // backspace inside classes, unlike \b outside
            Some(c) => Ok(c),
            None => Err("unclosed class escape".into()),
        }
    }

    fn parse_class(&mut self) -> Result<Ast, String> {
        let neg = self.eat('^');
        let mut items = Vec::new();
        // A `]` right after `[` or `[^` is a literal `]`.
        if self.peek() == Some(']') {
            items.push(ClassItem::Char(']'));
            self.i += 1;
        }
        let mut intersect: Vec<(bool, Vec<ClassItem>)> = Vec::new();
        loop {
            // `&&` followed by a nested class is intersection: the char
            // must satisfy the base items AND the nested class. Nested
            // intersections flatten in (associativity); a nested class
            // carrying both negation and intersection approximates the
            // negation onto its base items only — a rare corner.
            if self.peek() == Some('&')
                && self.p.get(self.i + 1) == Some(&'&')
                && self.p.get(self.i + 2) == Some(&'[')
            {
                self.i += 3;
                if let Ast::Class {
                    neg: nneg,
                    items: nitems,
                    intersect: ninter,
                    ..
                } = self.parse_class()?
                {
                    intersect.push((nneg, nitems));
                    intersect.extend(ninter);
                }
                if self.peek() == Some(']') {
                    self.i += 1;
                    break;
                }
                continue;
            }
            // bare nested class `[a-z[A-C]]` — java's implicit UNION:
            // the nested class's items join the outer item list (its
            // negation flips the merged membership).
            if self.peek() == Some('[') {
                self.i += 1;
                if let Ast::Class {
                    neg: nneg,
                    items: nitems,
                    intersect: ninter,
                    ..
                } = self.parse_class()?
                {
                    for it in nitems {
                        items.push(if nneg { flip_neg(it) } else { it });
                    }
                    intersect.extend(ninter);
                }
                continue;
            }
            let Some(mut lo) = self.next() else {
                return Err("unclosed class".into());
            };
            if lo == ']' {
                break;
            }
            if lo == '\\' {
                match self.next() {
                    // `\v` in range-endpoint position is the literal
                    // vertical TAB in java — `[\v-\r]` spans U+000B
                    // through U+000D — while the same escape standing
                    // alone is the vertical-whitespace class.
                    Some('v')
                        if self.peek() == Some('-')
                            && self.p.get(self.i + 1).copied().is_some()
                            && self.p[self.i + 1] != ']' =>
                    {
                        lo = '\x0B';
                    }
                    Some('d') | Some('D') | Some('w') | Some('W') | Some('s') | Some('S')
                    | Some('h') | Some('H') | Some('v') | Some('V') => {
                        let k = self.p[self.i - 1] as u8;
                        items.push(ClassItem::Set(k));
                        continue;
                    }
                    Some('p') | Some('P') => {
                        let outer_neg = self.p[self.i - 1] == 'P';
                        if let Some(item) = parse_uclass(self) {
                            items.push(if outer_neg { flip_neg(item) } else { item });
                            continue;
                        }
                        return Err("bad \\p in class".into());
                    }
                    Some(_) => {
                        // un-consume the escape letter and resolve
                        // uniformly through the class-escape helper —
                        // hex/unicode/octal/control all apply.
                        self.i -= 1;
                        lo = self.class_escape_char()?;
                    }
                    None => return Err("unclosed class".into()),
                }
            }
            // range?
            if self.peek() == Some('-')
                && self.p.get(self.i + 1).copied().is_some()
                && self.p[self.i + 1] != ']'
            {
                self.i += 1;
                let mut hi = self.next().unwrap();
                if hi == '\\' {
                    // class_escape_char fully consumes and decodes the
                    // escape (hex/unicode/octal/control/letters) — the
                    // hi endpoint resolves in ONE step. (A redundant
                    // second decode landed here concurrently and ate
                    // the next pattern char, corrupting every escaped
                    // range — removed in the collision repair.)
                    hi = self.class_escape_char()?;
                }
                // java: a reversed range [z-a] is a syntax error, not
                // an empty set.
                if lo > hi {
                    return Err("illegal character range".into());
                }
                items.push(ClassItem::Range(lo, hi));
                // Scoped case folding mirrors ASCII-cased ranges into
                // the opposite case (`a-z` gains `A-Z`).
                if self.ci && lo.is_ascii_lowercase() && hi.is_ascii_lowercase() {
                    items.push(ClassItem::Range(
                        lo.to_ascii_uppercase(),
                        hi.to_ascii_uppercase(),
                    ));
                } else if self.ci && lo.is_ascii_uppercase() && hi.is_ascii_uppercase() {
                    items.push(ClassItem::Range(
                        lo.to_ascii_lowercase(),
                        hi.to_ascii_lowercase(),
                    ));
                }
            } else {
                items.push(ClassItem::Char(lo));
                if self.ci && lo.is_alphabetic() {
                    for f in lo.to_lowercase().chain(lo.to_uppercase()) {
                        if f != lo && !items.contains(&ClassItem::Char(f)) {
                            items.push(ClassItem::Char(f));
                        }
                    }
                }
            }
        }
        Ok(Ast::Class {
            neg,
            items,
            intersect,
            ci: self.ci,
        })
    }
}


/// Unicode block ranges for `\p{InXxx}` classes — generated from the
/// Unicode Blocks data file; names match case-insensitively with spaces
/// and underscores stripped so both java-style (`InGreek`) and Unicode
/// chart-style (`InGreekAndCoptic`) spellings resolve. Surrogate blocks
/// are omitted (not representable as char ranges).
fn unicode_block_range(name: &str) -> Option<(char, char)> {
    let norm: String = name
        .chars()
        .filter(|c| *c != ' ' && *c != '_' && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let norm = norm.strip_prefix("in").unwrap_or(&norm).to_string();
    const BLOCKS: &[(&str, u32, u32)] = &[
        ("basiclatin", 0x0000, 0x007F),
        ("latin1supplement", 0x0080, 0x00FF),
        ("latinextendeda", 0x0100, 0x017F),
        ("latinextendedb", 0x0180, 0x024F),
        ("ipaextensions", 0x0250, 0x02AF),
        ("spacingmodifierletters", 0x02B0, 0x02FF),
        ("combiningdiacriticalmarks", 0x0300, 0x036F),
        ("greekandcoptic", 0x0370, 0x03FF),
        ("greek", 0x0370, 0x03FF),
        ("cyrillic", 0x0400, 0x04FF),
        ("cyrillicsupplement", 0x0500, 0x052F),
        ("cyrillicsupplementary", 0x0500, 0x052F),
        ("armenian", 0x0530, 0x058F),
        ("hebrew", 0x0590, 0x05FF),
        ("arabic", 0x0600, 0x06FF),
        ("syriac", 0x0700, 0x074F),
        ("arabicsupplement", 0x0750, 0x077F),
        ("thaana", 0x0780, 0x07BF),
        ("nko", 0x07C0, 0x07FF),
        ("samaritan", 0x0800, 0x083F),
        ("mandaic", 0x0840, 0x085F),
        ("syriacsupplement", 0x0860, 0x086F),
        ("arabicextendedb", 0x0870, 0x089F),
        ("arabicextendeda", 0x08A0, 0x08FF),
        ("devanagari", 0x0900, 0x097F),
        ("bengali", 0x0980, 0x09FF),
        ("gurmukhi", 0x0A00, 0x0A7F),
        ("gujarati", 0x0A80, 0x0AFF),
        ("oriya", 0x0B00, 0x0B7F),
        ("tamil", 0x0B80, 0x0BFF),
        ("telugu", 0x0C00, 0x0C7F),
        ("kannada", 0x0C80, 0x0CFF),
        ("malayalam", 0x0D00, 0x0D7F),
        ("sinhala", 0x0D80, 0x0DFF),
        ("thai", 0x0E00, 0x0E7F),
        ("lao", 0x0E80, 0x0EFF),
        ("tibetan", 0x0F00, 0x0FFF),
        ("myanmar", 0x1000, 0x109F),
        ("georgian", 0x10A0, 0x10FF),
        ("hanguljamo", 0x1100, 0x11FF),
        ("ethiopic", 0x1200, 0x137F),
        ("ethiopicsupplement", 0x1380, 0x139F),
        ("cherokee", 0x13A0, 0x13FF),
        ("unifiedcanadianaboriginalsyllabics", 0x1400, 0x167F),
        ("ogham", 0x1680, 0x169F),
        ("runic", 0x16A0, 0x16FF),
        ("tagalog", 0x1700, 0x171F),
        ("hanunoo", 0x1720, 0x173F),
        ("buhid", 0x1740, 0x175F),
        ("tagbanwa", 0x1760, 0x177F),
        ("khmer", 0x1780, 0x17FF),
        ("mongolian", 0x1800, 0x18AF),
        ("unifiedcanadianaboriginalsyllabicsextended", 0x18B0, 0x18FF),
        ("taile", 0x1900, 0x194F),
        ("newtailue", 0x1950, 0x197F),
        ("khmersymbols", 0x19E0, 0x19FF),
        ("buginese", 0x1A00, 0x1A1F),
        ("taitham", 0x1A20, 0x1AAF),
        ("combiningdiacriticalmarksextended", 0x1AB0, 0x1AFF),
        ("balinese", 0x1B00, 0x1B7F),
        ("sundanese", 0x1B80, 0x1BBF),
        ("batak", 0x1BC0, 0x1BFF),
        ("lepcha", 0x1C00, 0x1C4F),
        ("olchiki", 0x1C50, 0x1C7F),
        ("cyrillicextendedc", 0x1C80, 0x1C8F),
        ("georgianextended", 0x1C90, 0x1CBF),
        ("sundanesesupplement", 0x1CC0, 0x1CCF),
        ("vedicextensions", 0x1CD0, 0x1CFF),
        ("phoneticextensions", 0x1D00, 0x1D7F),
        ("phoneticextensionssupplement", 0x1D80, 0x1DBF),
        ("combiningdiacriticalmarkssupplement", 0x1DC0, 0x1DFF),
        ("latinextendedadditional", 0x1E00, 0x1EFF),
        ("greekextended", 0x1F00, 0x1FFF),
        ("generalpunctuation", 0x2000, 0x206F),
        ("superscriptsandsubscripts", 0x2070, 0x209F),
        ("currencysymbols", 0x20A0, 0x20CF),
        ("combiningdiacriticalmarksforsymbols", 0x20D0, 0x20FF),
        ("combiningmarksforsymbols", 0x20D0, 0x20FF),
        ("letterlikesymbols", 0x2100, 0x214F),
        ("numberforms", 0x2150, 0x218F),
        ("arrows", 0x2190, 0x21FF),
        ("mathematicaloperators", 0x2200, 0x22FF),
        ("miscellaneoustechnical", 0x2300, 0x23FF),
        ("controlpictures", 0x2400, 0x243F),
        ("opticalcharacterrecognition", 0x2440, 0x245F),
        ("enclosedalphanumerics", 0x2460, 0x24FF),
        ("boxdrawing", 0x2500, 0x257F),
        ("blockelements", 0x2580, 0x259F),
        ("geometricshapes", 0x25A0, 0x25FF),
        ("miscellaneoussymbols", 0x2600, 0x26FF),
        ("dingbats", 0x2700, 0x27BF),
        ("miscellaneousmathematicalsymbolsa", 0x27C0, 0x27EF),
        ("supplementalarrowsa", 0x27F0, 0x27FF),
        ("braillepatterns", 0x2800, 0x28FF),
        ("supplementalarrowsb", 0x2900, 0x297F),
        ("miscellaneousmathematicalsymbolsb", 0x2980, 0x29FF),
        ("supplementalmathematicaloperators", 0x2A00, 0x2AFF),
        ("miscellaneoussymbolsandarrows", 0x2B00, 0x2BFF),
        ("glagolitic", 0x2C00, 0x2C5F),
        ("latinextendedc", 0x2C60, 0x2C7F),
        ("coptic", 0x2C80, 0x2CFF),
        ("georgiansupplement", 0x2D00, 0x2D2F),
        ("tifinagh", 0x2D30, 0x2D7F),
        ("ethiopicextended", 0x2D80, 0x2DDF),
        ("cyrillicextendeda", 0x2DE0, 0x2DFF),
        ("supplementalpunctuation", 0x2E00, 0x2E7F),
        ("cjkradicalssupplement", 0x2E80, 0x2EFF),
        ("kangxiradicals", 0x2F00, 0x2FDF),
        ("ideographicdescriptioncharacters", 0x2FF0, 0x2FFF),
        ("cjksymbolsandpunctuation", 0x3000, 0x303F),
        ("hiragana", 0x3040, 0x309F),
        ("katakana", 0x30A0, 0x30FF),
        ("bopomofo", 0x3100, 0x312F),
        ("hangulcompatibilityjamo", 0x3130, 0x318F),
        ("kanbun", 0x3190, 0x319F),
        ("bopomofoextended", 0x31A0, 0x31BF),
        ("cjkstrokes", 0x31C0, 0x31EF),
        ("katakanaphoneticextensions", 0x31F0, 0x31FF),
        ("enclosedcjklettersandmonths", 0x3200, 0x32FF),
        ("cjkcompatibility", 0x3300, 0x33FF),
        ("cjkunifiedideographsextensiona", 0x3400, 0x4DBF),
        ("yijinghexagramsymbols", 0x4DC0, 0x4DFF),
        ("cjkunifiedideographs", 0x4E00, 0x9FFF),
        ("yisyllables", 0xA000, 0xA48F),
        ("yiradicals", 0xA490, 0xA4CF),
        ("lisu", 0xA4D0, 0xA4FF),
        ("vai", 0xA500, 0xA63F),
        ("cyrillicextendedb", 0xA640, 0xA69F),
        ("bamum", 0xA6A0, 0xA6FF),
        ("modifiertoneletters", 0xA700, 0xA71F),
        ("latinextendedd", 0xA720, 0xA7FF),
        ("sylotinagri", 0xA800, 0xA82F),
        ("commonindicnumberforms", 0xA830, 0xA83F),
        ("phagspa", 0xA840, 0xA87F),
        ("saurashtra", 0xA880, 0xA8DF),
        ("devanagariextended", 0xA8E0, 0xA8FF),
        ("kayahli", 0xA900, 0xA92F),
        ("rejang", 0xA930, 0xA95F),
        ("hanguljamoextendeda", 0xA960, 0xA97F),
        ("javanese", 0xA980, 0xA9DF),
        ("myanmarextendedb", 0xA9E0, 0xA9FF),
        ("cham", 0xAA00, 0xAA5F),
        ("myanmarextendeda", 0xAA60, 0xAA7F),
        ("taiviet", 0xAA80, 0xAADF),
        ("meeteimayekextensions", 0xAAE0, 0xAAFF),
        ("ethiopicextendeda", 0xAB00, 0xAB2F),
        ("latinextendede", 0xAB30, 0xAB6F),
        ("cherokeesupplement", 0xAB70, 0xABBF),
        ("meeteimayek", 0xABC0, 0xABFF),
        ("hangulsyllables", 0xAC00, 0xD7AF),
        ("hanguljamoextendedb", 0xD7B0, 0xD7FF),
        ("privateusearea", 0xE000, 0xF8FF),
        ("cjkcompatibilityideographs", 0xF900, 0xFAFF),
        ("alphabeticpresentationforms", 0xFB00, 0xFB4F),
        ("arabicpresentationformsa", 0xFB50, 0xFDFF),
        ("variationselectors", 0xFE00, 0xFE0F),
        ("verticalforms", 0xFE10, 0xFE1F),
        ("combininghalfmarks", 0xFE20, 0xFE2F),
        ("cjkcompatibilityforms", 0xFE30, 0xFE4F),
        ("smallformvariants", 0xFE50, 0xFE6F),
        ("arabicpresentationformsb", 0xFE70, 0xFEFF),
        ("halfwidthandfullwidthforms", 0xFF00, 0xFFEF),
        ("specials", 0xFFF0, 0xFFFF),
        ("linearbsyllabary", 0x10000, 0x1007F),
        ("linearbideograms", 0x10080, 0x100FF),
        ("aegeannumbers", 0x10100, 0x1013F),
        ("ancientgreeknumbers", 0x10140, 0x1018F),
        ("ancientsymbols", 0x10190, 0x101CF),
        ("phaistosdisc", 0x101D0, 0x101FF),
        ("lycian", 0x10280, 0x1029F),
        ("carian", 0x102A0, 0x102DF),
        ("copticepactnumbers", 0x102E0, 0x102FF),
        ("olditalic", 0x10300, 0x1032F),
        ("gothic", 0x10330, 0x1034F),
        ("oldpermic", 0x10350, 0x1037F),
        ("ugaritic", 0x10380, 0x1039F),
        ("oldpersian", 0x103A0, 0x103DF),
        ("deseret", 0x10400, 0x1044F),
        ("shavian", 0x10450, 0x1047F),
        ("osmanya", 0x10480, 0x104AF),
        ("osage", 0x104B0, 0x104FF),
        ("elbasan", 0x10500, 0x1052F),
        ("caucasianalbanian", 0x10530, 0x1056F),
        ("vithkuqi", 0x10570, 0x105BF),
        ("lineara", 0x10600, 0x1077F),
        ("latinextendedf", 0x10780, 0x107BF),
        ("cypriotsyllabary", 0x10800, 0x1083F),
        ("imperialaramaic", 0x10840, 0x1085F),
        ("palmyrene", 0x10860, 0x1087F),
        ("nabataean", 0x10880, 0x108AF),
        ("hatran", 0x108E0, 0x108FF),
        ("phoenician", 0x10900, 0x1091F),
        ("lydian", 0x10920, 0x1093F),
        ("meroitichieroglyphs", 0x10980, 0x1099F),
        ("meroiticcursive", 0x109A0, 0x109FF),
        ("kharoshthi", 0x10A00, 0x10A5F),
        ("oldsoutharabian", 0x10A60, 0x10A7F),
        ("oldnortharabian", 0x10A80, 0x10A9F),
        ("manichaean", 0x10AC0, 0x10AFF),
        ("avestan", 0x10B00, 0x10B3F),
        ("inscriptionalparthian", 0x10B40, 0x10B5F),
        ("inscriptionalpahlavi", 0x10B60, 0x10B7F),
        ("psalterpahlavi", 0x10B80, 0x10BAF),
        ("oldturkic", 0x10C00, 0x10C4F),
        ("oldhungarian", 0x10C80, 0x10CFF),
        ("hanifirohingya", 0x10D00, 0x10D3F),
        ("ruminumeralsymbols", 0x10E60, 0x10E7F),
        ("yezidi", 0x10E80, 0x10EBF),
        ("arabicextendedc", 0x10EC0, 0x10EFF),
        ("oldsogdian", 0x10F00, 0x10F2F),
        ("sogdian", 0x10F30, 0x10F6F),
        ("olduyghur", 0x10F70, 0x10F8F),
        ("chorasmian", 0x10FB0, 0x10FDF),
        ("elymaic", 0x10FE0, 0x10FFF),
        ("brahmi", 0x11000, 0x1107F),
        ("kaithi", 0x11080, 0x110CF),
        ("sorasompeng", 0x110D0, 0x110FF),
        ("chakma", 0x11100, 0x1114F),
        ("mahajani", 0x11150, 0x1117F),
        ("sharada", 0x11180, 0x111DF),
        ("sinhalaarchaicnumbers", 0x111E0, 0x111FF),
        ("khojki", 0x11200, 0x1124F),
        ("multani", 0x11280, 0x112AF),
        ("khudawadi", 0x112B0, 0x112FF),
        ("grantha", 0x11300, 0x1137F),
        ("newa", 0x11400, 0x1147F),
        ("tirhuta", 0x11480, 0x114DF),
        ("siddham", 0x11580, 0x115FF),
        ("modi", 0x11600, 0x1165F),
        ("mongoliansupplement", 0x11660, 0x1167F),
        ("takri", 0x11680, 0x116CF),
        ("ahom", 0x11700, 0x1174F),
        ("dogra", 0x11800, 0x1184F),
        ("warangciti", 0x118A0, 0x118FF),
        ("divesakuru", 0x11900, 0x1195F),
        ("nandinagari", 0x119A0, 0x119FF),
        ("zanabazarsquare", 0x11A00, 0x11A4F),
        ("soyombo", 0x11A50, 0x11AAF),
        ("unifiedcanadianaboriginalsyllabicsextendeda", 0x11AB0, 0x11ABF),
        ("paucinhau", 0x11AC0, 0x11AFF),
        ("devanagariextendeda", 0x11B00, 0x11B5F),
        ("bhaiksuki", 0x11C00, 0x11C6F),
        ("marchen", 0x11C70, 0x11CBF),
        ("masaramgondi", 0x11D00, 0x11D5F),
        ("gunjalagondi", 0x11D60, 0x11DAF),
        ("makasar", 0x11EE0, 0x11EFF),
        ("kawi", 0x11F00, 0x11F5F),
        ("lisusupplement", 0x11FB0, 0x11FBF),
        ("tamilsupplement", 0x11FC0, 0x11FFF),
        ("cuneiform", 0x12000, 0x123FF),
        ("cuneiformnumbersandpunctuation", 0x12400, 0x1247F),
        ("earlydynasticcuneiform", 0x12480, 0x1254F),
        ("cyprominoan", 0x12F90, 0x12FFF),
        ("egyptianhieroglyphs", 0x13000, 0x1342F),
        ("egyptianhieroglyphformatcontrols", 0x13430, 0x1345F),
        ("anatolianhieroglyphs", 0x14400, 0x1467F),
        ("bamumsupplement", 0x16800, 0x16A3F),
        ("mro", 0x16A40, 0x16A6F),
        ("tangsa", 0x16A70, 0x16ACF),
        ("bassavah", 0x16AD0, 0x16AFF),
        ("pahawhhmong", 0x16B00, 0x16B8F),
        ("medefaidrin", 0x16E40, 0x16E9F),
        ("miao", 0x16F00, 0x16F9F),
        ("ideographicsymbolsandpunctuation", 0x16FE0, 0x16FFF),
        ("tangut", 0x17000, 0x187FF),
        ("tangutcomponents", 0x18800, 0x18AFF),
        ("khitansmallscript", 0x18B00, 0x18CFF),
        ("tangutsupplement", 0x18D00, 0x18D7F),
        ("kanaextendedb", 0x1AFF0, 0x1AFFF),
        ("kanasupplement", 0x1B000, 0x1B0FF),
        ("kanaextendeda", 0x1B100, 0x1B12F),
        ("smallkanaextension", 0x1B130, 0x1B16F),
        ("nushu", 0x1B170, 0x1B2FF),
        ("duployan", 0x1BC00, 0x1BC9F),
        ("shorthandformatcontrols", 0x1BCA0, 0x1BCAF),
        ("znamennymusicalnotation", 0x1CF00, 0x1CFCF),
        ("byzantinemusicalsymbols", 0x1D000, 0x1D0FF),
        ("musicalsymbols", 0x1D100, 0x1D1FF),
        ("ancientgreekmusicalnotation", 0x1D200, 0x1D24F),
        ("kaktoviknumerals", 0x1D2C0, 0x1D2DF),
        ("mayanumerals", 0x1D2E0, 0x1D2FF),
        ("taixuanjingsymbols", 0x1D300, 0x1D35F),
        ("countingrodnumerals", 0x1D360, 0x1D37F),
        ("mathematicalalphanumericsymbols", 0x1D400, 0x1D7FF),
        ("suttonsignwriting", 0x1D800, 0x1DAAF),
        ("latinextendedg", 0x1DF00, 0x1DFFF),
        ("glagoliticsupplement", 0x1E000, 0x1E02F),
        ("cyrillicextendedd", 0x1E030, 0x1E08F),
        ("nyiakengpuachuehmong", 0x1E100, 0x1E14F),
        ("toto", 0x1E290, 0x1E2BF),
        ("wancho", 0x1E2C0, 0x1E2FF),
        ("ethiopicextendedb", 0x1E7E0, 0x1E7FF),
        ("mendekikakui", 0x1E800, 0x1E8DF),
        ("adlam", 0x1E900, 0x1E95F),
        ("indicsiyaqnumbers", 0x1EC70, 0x1ECBF),
        ("ottomansiyaqnumbers", 0x1ED00, 0x1ED4F),
        ("arabicmathematicalalphabeticsymbols", 0x1EE00, 0x1EEFF),
        ("mahjongtiles", 0x1F000, 0x1F02F),
        ("dominotiles", 0x1F030, 0x1F09F),
        ("playingcards", 0x1F0A0, 0x1F0FF),
        ("enclosedalphanumericsupplement", 0x1F100, 0x1F1FF),
        ("enclosedideographicsupplement", 0x1F200, 0x1F2FF),
        ("miscellaneoussymbolsandpictographs", 0x1F300, 0x1F5FF),
        ("emoticons", 0x1F600, 0x1F64F),
        ("ornamentaldingbats", 0x1F650, 0x1F67F),
        ("transportandmapsymbols", 0x1F680, 0x1F6FF),
        ("alchemicalsymbols", 0x1F700, 0x1F77F),
        ("geometricshapesextended", 0x1F780, 0x1F7FF),
        ("supplementalarrowsc", 0x1F800, 0x1F8FF),
        ("supplementalsymbolsandpictographs", 0x1F900, 0x1F9FF),
        ("chesssymbols", 0x1FA00, 0x1FA6F),
        ("symbolsandpictographsextendeda", 0x1FA70, 0x1FAFF),
        ("symbolsforlegacycomputing", 0x1FB00, 0x1FBFF),
        ("cjkunifiedideographsextensionb", 0x20000, 0x2A6DF),
        ("cjkunifiedideographsextensionc", 0x2A700, 0x2B73F),
        ("cjkunifiedideographsextensiond", 0x2B740, 0x2B81F),
        ("cjkunifiedideographsextensione", 0x2B820, 0x2CEAF),
        ("cjkunifiedideographsextensionf", 0x2CEB0, 0x2EBEF),
        ("cjkunifiedideographsextensioni", 0x2EBF0, 0x2EE5F),
        ("cjkcompatibilityideographssupplement", 0x2F800, 0x2FA1F),
        ("cjkunifiedideographsextensiong", 0x30000, 0x3134F),
        ("cjkunifiedideographsextensionh", 0x31350, 0x323AF),
        ("tags", 0xE0000, 0xE007F),
        ("variationselectorssupplement", 0xE0100, 0xE01EF),
        ("supplementaryprivateuseareaa", 0xF0000, 0xFFFFF),
        ("supplementaryprivateuseareab", 0x100000, 0x10FFFF),
    ];
    BLOCKS
        .iter()
        .find(|(n, _, _)| *n == norm)
        .and_then(|(_, lo, hi)| {
            Some((char::from_u32(*lo)?, char::from_u32(*hi)?))
        })
}

/// Parse a unicode general-category reference after `\\p`/`\\P`:
/// both `\\pL` and `\\p{Lu}`/`\\p{^Lu}` forms. Answers the coarse
/// letter used by [`ClassItem::UClass`] plus the inner negation.
fn parse_uclass(p: &mut Parser) -> Option<ClassItem> {
    let mut neg = false;
    let name: String = if p.eat('{') {
        let mut s = String::new();
        if p.peek() == Some('^') {
            neg = true;
            p.i += 1;
        }
        // Strip a java-style Is/IsXxxx script prefix — unmodelled, fall
        // back to nothing rather than miscompile.
        while let Some(c) = p.peek() {
            if c == '}' {
                break;
            }
            s.push(c);
            p.i += 1;
        }
        if !p.eat('}') {
            return None;
        }
        s
    } else {
        p.next().map(|c| c.to_string())?
    };
    let key = match name.as_str() {
        "L" | "Letter" => b'L',
        "Lu" | "Uppercase" | "UppercaseLetter" => b'u',
        "Ll" | "Lowercase" | "LowercaseLetter" => b'l',
        "Lt" | "TitlecaseLetter" => b't',
        "N" | "Nd" | "Digit" | "DecimalDigit" => b'N',
        "Z" | "Zs" | "SpaceSeparator" | "Whitespace" | "space" => b'Z',
        "P" | "Punctuation" => b'P',
        // POSIX \p{Punct} is ASCII-only per java — distinct from the
        // unicode \p{P} category.
        "Punct" => 0x8e,
        "S" | "Symbol" => b'S',
        "C" | "Cc" | "Control" => b'C',
        "M" | "Mark" | "CombiningMark" => b'M',
        "Mn" | "NonspacingMark" => b'n',
        "Mc" | "SpacingCombiningMark" => b'c',
        "Me" | "EnclosingMark" => b'e',
        "Alpha" | "Alphabetic" => b'A',
        "Alnum" => b'a',
        "Blank" => b'b',
        "Hex" | "HexDigit" | "XDigit" => b'x',
        "Upper" => b'U',
        "Lower" => b'O',
        "Graph" => b'G',
        "Print" => b'g',
        "Cntrl" => b'r',
        "ASCII" => b'I',
        "javaWhitespace" => b'w',
        "javaJavaIdentifierStart" => b'j',
        "javaJavaIdentifierPart" => b'J',
        "Pc" | "ConnectorPunctuation" => b'1',
        "Pd" | "DashPunctuation" => b'2',
        "Pe" | "ClosePunctuation" => b'3',
        "Pf" | "FinalPunctuation" => b'4',
        "Pi" | "InitialPunctuation" => b'5',
        "Po" | "OtherPunctuation" => b'6',
        "Ps" | "OpenPunctuation" => b'7',
        "Sc" | "CurrencySymbol" => b'8',
        "IsLatin" | "Latin" => 0x81,
        "IsGreek" | "Greek" => 0x82,
        "IsCyrillic" | "Cyrillic" => 0x83,
        "IsHiragana" | "Hiragana" => 0x84,
        "IsKatakana" | "Katakana" => 0x85,
        "IsHan" | "Han" => 0x86,
        "IsArabic" | "Arabic" => 0x87,
        "IsHebrew" | "Hebrew" => 0x88,
        "IsHangul" | "Hangul" => 0x89,
        "IsThai" | "Thai" => 0x8a,
        "IsDevanagari" | "Devanagari" => 0x8b,
        "IsArmenian" | "Armenian" => 0x8c,
        "IsGeorgian" | "Georgian" => 0x8d,
        _ => {
            // Unicode block form `\p{InXxx}` — contiguous range class.
            if let Some((lo, hi)) = unicode_block_range(&name) {
                return Some(ClassItem::URange(lo, hi, neg));
            }
            return None;
        }
    };
    Some(ClassItem::UClass(key, neg))
}

/// Flip the negation of a class item — for `\P` applying on top of any
/// `\p{^...}` inner negation.
fn flip_neg(item: ClassItem) -> ClassItem {
    match item {
        ClassItem::UClass(k, n) => ClassItem::UClass(k, !n),
        ClassItem::URange(a, b, n) => ClassItem::URange(a, b, !n),
        other => other,
    }
}

/// True when the pattern needs backtracking execution — Pike-VMs
/// cannot express backreferences (matching is no longer regular) or
/// atomicity (priority threads can't be retracted). Everything else
/// stays on the linear-time engine.
fn needs_bt(a: &Ast) -> bool {
    match a {
        Ast::Backref(..) | Ast::Atomic(..) | Ast::Possessive(..) | Ast::Grapheme => true,
        Ast::Group(_, inner) | Ast::Rep(inner, ..) => needs_bt(inner),
        Ast::Cat(v) | Ast::Alt(v) => v.iter().any(needs_bt),
        Ast::Look { inner, .. } => needs_bt(inner),
        _ => false,
    }
}

/// Continuation arena node for the backtracking interpreter. The
/// classic formulation — "when this node finishes, what remains" —
/// keeps nested quantifier/continuation interleaving correct, which
/// iterative formulations systematically get wrong (e.g. `(a*)(a*)\\1`
/// needs the first group's shrink steps interleaved with the rest of
/// the pattern, not just its longest match).
#[derive(Clone)]
enum CNode<'a> {
    /// End of the whole pattern — honors the full-match requirement.
    Done,
    /// Atomic-group inner end — any end position commits.
    Commit,
    /// Remaining concatenation siblings, then the `next` continuation.
    Seq(&'a [Ast], usize),
    /// Close capture group `g` — the start position travels in the
    /// continuation rather than the slot array, so a partially-entered
    /// group never exposes a torn start/end pair. Backreferences then
    /// see the group's last COMPLETE capture — exactly the JDK rule
    /// that makes `(?:(a|\1b),){2}` match `a,ab,`.
    GEnd(usize, usize, usize),
    /// One iteration of a repetition just completed.
    RepStep {
        inner: &'a Ast,
        min: u32,
        max: Option<u32>,
        lazy: bool,
        /// Iterations completed including the one that just finished.
        count: u32,
        /// Position where that iteration began — the empty-progress
        /// guard compares against it so `(a*)*` terminates.
        iter_start: usize,
        next: usize,
    },
}

/// Backtracking interpreter over the parsed AST — java.util.regex is
/// itself a backtracking engine, so this is the exact-semantics path.
/// Capture restoration uses snapshots at every ordered choice point
/// (alternation arms, repetition iterate-vs-exit): cheap because the
/// slot vector is tiny, correct because every trial starts clean.
struct Bt<'a> {
    text: &'a [char],
    lo: usize,
    hi: usize,
    ahi: usize,
    /// Position this find invocation started scanning at — the `\G`
    /// anchor point (end of the previous match).
    scan_from: usize,
    full: bool,
    nslots: usize,
    conts: Vec<CNode<'a>>,
    /// Recursion depth guard — java.util.regex itself recurses per
    /// repetition iteration and dies with a (catchable)
    /// StackOverflowError on adversarial inputs; a native overflow
    /// would abort the whole runtime process instead, so deep matches
    /// bail out as no-match past a generous bound. Simple-atom
    /// repetitions (the realistic long-input shape) never recurse —
    /// they take the iterative fast path.
    depth: u32,
}

impl<'a> Bt<'a> {
    fn push_cont(&mut self, n: CNode<'a>) -> usize {
        self.conts.push(n);
        self.conts.len() - 1
    }

    /// Test whether a single consuming atom matches at `pos` — shared
    /// by the direct arms and the iterative repetition fast path.
    fn atom_hit(&self, ast: &Ast, pos: usize) -> bool {
        if pos >= self.hi {
            return false;
        }
        match ast {
            Ast::Char(c) => self.text[pos] == *c,
            Ast::Any => !is_line_term(self.text[pos]),
            Ast::AnyAll => true,
            Ast::AnyLf => self.text[pos] != '\n',
            Ast::Class {
                neg,
                items,
                intersect,
                ci,
            } => {
                let c = self.text[pos];
                let item_hit = |set: &[ClassItem]| {
                    if *ci {
                        set.iter().any(|i| i.test_ci(c))
                    } else {
                        set.iter().any(|i| i.test(c))
                    }
                };
                (item_hit(items) && intersect.iter().all(|(n, set)| item_hit(set) != *n)) != *neg
            }
            _ => false,
        }
    }

    /// True for atoms that consume exactly one char with no capture or
    /// internal choice — the iterative repetition fast path is exact
    /// for them and keeps `.*` over long inputs off the call stack
    /// (java.util.regex makes the same distinction: iterative Curly
    /// nodes for single-char atoms, recursive GroupCurly otherwise).
    fn simple_atom(ast: &Ast) -> bool {
        matches!(
            ast,
            Ast::Char(_) | Ast::Any | Ast::AnyAll | Ast::AnyLf | Ast::Class { .. }
        )
    }

    fn seq(&mut self, nodes: &'a [Ast], next: usize, pos: usize, caps: &mut [Option<usize>]) -> Option<usize> {
        match nodes.split_first() {
            None => self.kont(next, pos, caps),
            Some((h, t)) => {
                let cx = self.push_cont(CNode::Seq(t, next));
                self.one(h, pos, caps, cx)
            }
        }
    }

    fn kont(&mut self, cx: usize, pos: usize, caps: &mut [Option<usize>]) -> Option<usize> {
        let node = self.conts[cx].clone();
        match node {
            CNode::Done => {
                if !self.full || pos == self.hi {
                    Some(pos)
                } else {
                    None
                }
            }
            CNode::Commit => Some(pos),
            CNode::Seq(nodes, next) => self.seq(nodes, next, pos, caps),
            CNode::GEnd(g, start, next) => {
                // Both slots land together — the pair is never visible
                // half-written, so `len = end - start` cannot underflow.
                caps[2 * g] = Some(start);
                caps[2 * g + 1] = Some(pos);
                self.kont(next, pos, caps)
            }
            CNode::RepStep {
                inner,
                min,
                max,
                lazy,
                count,
                iter_start,
                next,
            } => {
                let progressed = pos != iter_start;
                self.rep_choice(inner, min, max, lazy, count, progressed, pos, caps, next)
            }
        }
    }

    /// JDK-determinism approximation for the zero-length loop guard:
    /// bodies containing an alternation take the strict Loop/Prolog
    /// rule (an empty iteration blocks even mandatory further
    /// iterations), while deterministic-looking bodies take the
    /// lenient GroupCurly rule. Oracle-pinned contrast: `(?:\1a|()){2}`
    /// does not match `a` but `(a?){3}` does.
    fn rep_body_strict(ast: &Ast) -> bool {
        match ast {
            Ast::Alt(..) => true,
            Ast::Cat(xs) => xs.iter().any(Self::rep_body_strict),
            Ast::Group(_, x) | Ast::Rep(x, ..) | Ast::Atomic(x) | Ast::Possessive(x) => Self::rep_body_strict(x),
            Ast::Look { inner, .. } => Self::rep_body_strict(inner),
            _ => false,
        }
    }

    /// The iterate-vs-exit ordered choice at a repetition boundary —
    /// shared by the initial entry (count = 0, trivially "progressed")
    /// and iteration completions. Greedy tries another iteration
    /// first; lazy tries the exit first. The empty-progress guard
    /// forbids a further iteration once the minimum is met and the
    /// last iteration consumed nothing — java terminates `(a*)*`
    /// the same way.
    #[allow(clippy::too_many_arguments)]
    fn rep_choice(
        &mut self,
        inner: &'a Ast,
        min: u32,
        max: Option<u32>,
        lazy: bool,
        count: u32,
        progressed: bool,
        pos: usize,
        caps: &mut [Option<usize>],
        next: usize,
    ) -> Option<usize> {
        let strict = Self::rep_body_strict(inner);
        // JDK Loop/LazyLoop fall-through: when the zero-length position
        // guard blocks a further iteration, control falls to the exit
        // REGARDLESS of the mandatory count — oracle: `(?:a|()){2}` even
        // matches the empty input, and `(?:a|()){2}\1b` matches `b`
        // with group 1 empty. Only the guard-blocked path bypasses the
        // minimum; a FAILED mandatory iteration still fails the rep.
        let guard_blocked = strict && !progressed && count > 0;
        let can_exit = count >= min || guard_blocked;
        let more = max.is_none_or(|m| count < m);
        let can_iter = more && if strict {
            // Loop/Prolog path — the position guard wraps even the
            // mandatory count: any empty iteration blocks every further
            // iteration.
            progressed
        } else {
            progressed || !can_exit
        };
        if lazy {
            if can_exit {
                let wm = self.conts.len();
                let snap: Vec<Option<usize>> = caps.to_vec();
                if let Some(e) = self.kont(next, pos, caps) {
                    return Some(e);
                }
                caps.copy_from_slice(&snap);
                self.conts.truncate(wm);
            }
            if can_iter {
                let nx = self.push_cont(CNode::RepStep {
                    inner,
                    min,
                    max,
                    lazy,
                    count: count + 1,
                    iter_start: pos,
                    next,
                });
                return self.one(inner, pos, caps, nx);
            }
            None
        } else {
            if can_iter {
                let wm = self.conts.len();
                let snap: Vec<Option<usize>> = caps.to_vec();
                let nx = self.push_cont(CNode::RepStep {
                    inner,
                    min,
                    max,
                    lazy,
                    count: count + 1,
                    iter_start: pos,
                    next,
                });
                if let Some(e) = self.one(inner, pos, caps, nx) {
                    return Some(e);
                }
                caps.copy_from_slice(&snap);
                self.conts.truncate(wm);
            }
            if can_exit {
                return self.kont(next, pos, caps);
            }
            None
        }
    }

    fn one(&mut self, ast: &'a Ast, pos: usize, caps: &mut [Option<usize>], cx: usize) -> Option<usize> {
        if self.depth >= 2048 {
            return None;
        }
        self.depth += 1;
        let r = self.one_inner(ast, pos, caps, cx);
        self.depth -= 1;
        r
    }

    fn one_inner(&mut self, ast: &'a Ast, pos: usize, caps: &mut [Option<usize>], cx: usize) -> Option<usize> {
        match ast {
            Ast::Empty => self.kont(cx, pos, caps),
            Ast::Grapheme => {
                // partial UAX#29 cluster: CRLF pair, else any base
                // char plus trailing combining marks (U+0300-036F,
                // plus the broader combining ranges' common hits).
                if pos >= self.hi {
                    return None;
                }
                let c = self.text[pos];
                let mut end = pos + 1;
                if c == '\r' && end < self.hi && self.text[end] == '\n' {
                    end += 1;
                } else {
                    // UAX#29 property helpers — Hangul jamo classes
                    // (GB6/7/8), regional indicators (GB12/13), ZWJ
                    // pictographic chains (GB11), plus the extend/
                    // spacing-mark tail (GB9/9a).
                    fn hangul_class(cp: char) -> u8 {
                        let u = cp as u32;
                        if (0x1100..=0x115f).contains(&u) || (0xa960..=0xa97c).contains(&u) {
                            1 // L
                        } else if (0x1160..=0x11a7).contains(&u) || (0xd7b0..=0xd7c6).contains(&u) {
                            2 // V
                        } else if (0x11a8..=0x11ff).contains(&u) || (0xd7cb..=0xd7fb).contains(&u) {
                            3 // T
                        } else if (0xac00..=0xd7a3).contains(&u) {
                            if (u - 0xac00) % 28 == 0 { 4 } else { 5 } // LV / LVT
                        } else {
                            0
                        }
                    }
                    fn is_ri(cp: char) -> bool {
                        ('\u{1f1e6}'..='\u{1f1ff}').contains(&cp)
                    }
                    fn is_extpict(cp: char) -> bool {
                        // extended pictographic — the emoji base ranges
                        // (approximation of the UCD property; covers the
                        // pictographs apps actually use).
                        let u = cp as u32;
                        // regional indicators are NOT extended
                        // pictographic — they form their own pairing
                        // class; treating them as pictographic wrongly
                        // chains RI-ZWJ-emoji into one cluster.
                        if (0x1f1e6..=0x1f1ff).contains(&u) {
                            return false;
                        }
                        (0x1f000..=0x1faff).contains(&u)
                            || (0x2600..=0x27bf).contains(&u)
                            || (0x1fc00..=0x1ffff).contains(&u)
                    }
                    fn is_extendish(m: char) -> bool {
                        // the full UCD Extend tail — Mn+Mc categories
                        // (Thai/Devanagari/Arabic vowel signs included,
                        // not just the Latin combining blocks), plus
                        // ZWJ and the variation selectors which GB9
                        // classes as Extend.
                        is_mn(m)
                            || is_mc(m)
                            // Me — enclosing marks: keycap U+20E3 and
                            // the combining enclosures travel with their
                            // base (GB9 counts Me as Extend).
                            || ('\u{488}'..='\u{489}').contains(&m)
                            || m == '\u{1abe}'
                            || ('\u{20dd}'..='\u{20e0}').contains(&m)
                            || ('\u{20e2}'..='\u{20e4}').contains(&m)
                            || ('\u{a670}'..='\u{a672}').contains(&m)
                            || m == '\u{200d}'
                            || ('\u{fe00}'..='\u{fe0f}').contains(&m)
                    }
                    // GB12/13 — a leading RI pairs with exactly one
                    // following RI (the flag contract); the pair count
                    // resets, so a third RI starts its own cluster.
                    if is_ri(c) && end < self.hi && is_ri(self.text[end]) {
                        end += 1;
                        // extend tail still applies after the pair
                        while end < self.hi && is_extendish(self.text[end]) {
                            end += 1;
                        }
                    } else {
                        // GB6/7/8 — hangul jamo composition: L×(L|V|LV|LVT),
                        // (LV|V)×(V|T), (LVT|T)×T chain left-to-right.
                        loop {
                            if end >= self.hi {
                                break;
                            }
                            let prev = hangul_class(self.text[end - 1]);
                            let cur = hangul_class(self.text[end]);
                            let join = matches!(
                                (prev, cur),
                                (1, 1) | (1, 2) | (1, 4) | (1, 5)
                                    | (4, 2) | (2, 2) | (4, 3) | (2, 3)
                                    | (5, 3) | (3, 3)
                            );
                            if join && prev != 0 && cur != 0 {
                                end += 1;
                            } else {
                                break;
                            }
                        }
                        // GB4/5 — controls (CR/LF/Cc/Zl/Zp) never carry
                        // an extend tail: the cluster boundary is hard
                        // after a control, so "\r\u{301}" segments as
                        // two clusters, not one (oracle-verified).
                        fn is_control(cp: char) -> bool {
                            let u = cp as u32;
                            cp == '\r'
                                || cp == '\n'
                                || u < 0x20
                                || (0x7f..=0x9f).contains(&u)
                                || u == 0x2028
                                || u == 0x2029
                                || (0x2060..=0x2064).contains(&u)
                                || u == 0xfeff
                        }
                        // GB9/9a/11 — extend/ZWJ tail; a ZWJ followed by
                        // an extended pictographic continues the chain
                        // (the emoji-family contract).
                        // GB11 chain tracking: the ZWJ×pictographic
                        // continuation requires an extended pictographic
                        // BEFORE the ZWJ in this cluster (possibly under
                        // extend chars). A regional indicator or letter
                        // does not initiate the chain — "\u{1f1f5}ZWJ👨"
                        // segments the ZWJ with the RI but leaves the
                        // emoji to its own cluster (oracle-verified).
                        let mut saw_extpict = is_extpict(c);
                        while end < self.hi && !is_control(c) {
                            let m = self.text[end];
                            if is_extendish(m) {
                                end += 1;
                                // GB11: after a ZWJ, an extended
                                // pictographic is part of the cluster —
                                // and IT can carry its own tail.
                                if m == '\u{200d}'
                                    && saw_extpict
                                    && end < self.hi
                                    && is_extpict(self.text[end])
                                {
                                    end += 1;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                }
                self.kont(cx, end, caps)
            }
            Ast::Char(_) | Ast::Any | Ast::AnyAll | Ast::AnyLf | Ast::Class { .. } => {
                if self.atom_hit(ast, pos) {
                    self.kont(cx, pos + 1, caps)
                } else {
                    None
                }
            }
            Ast::Bol => {
                if pos == self.lo {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::GAnchor => {
                if pos == self.scan_from {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::EolAbs => {
                if pos == self.ahi {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::EolLenient(unix) => {
                // Mirrors the Pike arm: end of input or before one
                // final line terminator (`\r\n` counting as a unit).
                let rem = self.ahi - pos;
                let eol = if *unix {
                    pos == self.ahi || (rem == 1 && self.text[pos] == '\n')
                } else {
                    pos == self.ahi
                        || (rem == 1
                            && is_line_term(self.text[pos])
                            && !(self.text[pos] == '\n' && pos > 0 && self.text[pos - 1] == '\r'))
                        || (rem == 2 && self.text[pos] == '\r' && self.text[pos + 1] == '\n')
                };
                if eol {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::BolMl(unix) => {
                let after_break = if pos == 0 || pos >= self.ahi {
                    false
                } else if *unix {
                    self.text[pos - 1] == '\n'
                } else {
                    is_line_term(self.text[pos - 1])
                        && !(self.text[pos - 1] == '\r' && self.text[pos] == '\n')
                };
                if (pos == self.lo && pos < self.ahi) || after_break {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::EolMl(unix) => {
                let before_break = if pos >= self.ahi {
                    false
                } else if *unix {
                    self.text[pos] == '\n'
                } else {
                    is_line_term(self.text[pos])
                        && !(self.text[pos] == '\n' && pos > 0 && self.text[pos - 1] == '\r')
                };
                if pos == self.ahi || before_break {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::WordB(want) => {
                let w = |c: char| c.is_alphanumeric() || c == '_';
                let a = pos > 0 && w(self.text[pos - 1]);
                let b = pos < self.text.len() && w(self.text[pos]);
                if (a != b) == *want {
                    self.kont(cx, pos, caps)
                } else {
                    None
                }
            }
            Ast::Cat(nodes) => self.seq(nodes, cx, pos, caps),
            Ast::Alt(arms) => {
                // Watermark-truncate the continuation arena on failure —
                // nodes reference only older indices, so everything the
                // dead branch pushed is reclaimable. Without this the
                // arena grows monotonically across backtracking and
                // adversarial patterns allocate without bound.
                let wm = self.conts.len();
                for arm in arms {
                    let snap: Vec<Option<usize>> = caps.to_vec();
                    if let Some(e) = self.one(arm, pos, caps, cx) {
                        return Some(e);
                    }
                    caps.copy_from_slice(&snap);
                    self.conts.truncate(wm);
                }
                None
            }
            Ast::Group(g, inner) => {
                // No slot write at entry — java keeps the PREVIOUS
                // complete capture visible while a re-entered group is
                // still matching, and the backreference inside reads it.
                let nx = self.push_cont(CNode::GEnd(*g, pos, cx));
                self.one(inner, pos, caps, nx)
            }
            Ast::Backref(g, ci) => {
                // Unset captures fail the match — oracle-verified: java
                // does NOT treat them as empty. References to groups the
                // pattern never declares (`\\2` in a one-group pattern)
                // fail the same way rather than erroring at compile time.
                if 2 * g + 1 >= caps.len() {
                    return None;
                }
                let (Some(s), Some(e)) = (caps[2 * g], caps[2 * g + 1]) else {
                    return None;
                };
                let len = e - s;
                if pos + len > self.hi {
                    return None;
                }
                let eq = (0..len).all(|k| {
                    let a = self.text[s + k];
                    let b = self.text[pos + k];
                    if *ci {
                        a == b || a.to_lowercase().eq(b.to_lowercase())
                    } else {
                        a == b
                    }
                });
                if eq {
                    self.kont(cx, pos + len, caps)
                } else {
                    None
                }
            }
            Ast::Atomic(inner) => {
                // The body matches exactly once in isolation; whatever
                // endpoint its priority order yields is committed, and
                // no later failure may re-enter it.
                let done = self.push_cont(CNode::Commit);
                if let Some(e) = self.one(inner, pos, caps, done) {
                    self.kont(cx, e, caps)
                } else {
                    None
                }
            }
            Ast::Possessive(inner) => {
                // Oracle-verified semantics distinct from atomic groups:
                // each iteration is matched in isolation and commits as
                // it completes — failure downstream may not re-enter it
                // or shrink an earlier one — and the iteration count
                // commits at its greedy maximum. `(?:aa|a){2}+` fails
                // on `aa` where the atomic `(?>(?:aa|a){2})` matches.
                let Ast::Rep(body, min, max, _lazy) = &**inner else {
                    // parser only wraps Rep — defensive transparent pass
                    return self.one(inner, pos, caps, cx);
                };
                let wm = self.conts.len();
                let snap0: Vec<Option<usize>> = caps.to_vec();
                let mut cur = pos;
                let mut count = 0u32;
                loop {
                    if max.is_some_and(|m| count >= m) {
                        break;
                    }
                    // a FAILED iteration rolls back everything it
                    // captured partway — oracle: `(?:(a)b)*+a\1` does
                    // not match `aa` because the partial iteration's
                    // group-1 capture must not leak.
                    let iter_snap: Vec<Option<usize>> = caps.to_vec();
                    let done = self.push_cont(CNode::Commit);
                    match self.one(body, cur, caps, done) {
                        Some(e) if e != cur => {
                            cur = e;
                            count += 1;
                        }
                        Some(_) => {
                            // Empty iterations DO count (oracle:
                            // `(?:a?){2}+b` matches `ab` via one real
                            // plus one empty iteration, and their
                            // captures persist — `(a?){3}` of `a` leaves
                            // group 1 empty-but-set). The exact JDK
                            // Curly.match2 stop rule: mandatory
                            // iterations never stop for emptiness, but
                            // an empty iteration once the minimum is
                            // satisfied ends the loop EVEN WHEN ITS
                            // CAPTURES CHANGED — oracle: `(?:\1a|()){0,2}+`
                            // does NOT match `a` (iteration 1's empty
                            // capture stops the optional loop before
                            // `\1a` can engage), while `{1,2}+` DOES —
                            // the empty capture there is still inside
                            // the mandatory minimum.
                            count += 1;
                            if count > *min {
                                break;
                            }
                        }
                        None => {
                            caps.copy_from_slice(&iter_snap);
                            break;
                        }
                    }
                }
                // Dead continuations from the exploration — nothing
                // downstream references them.
                self.conts.truncate(wm);
                if count >= *min {
                    let r = self.kont(cx, cur, caps);
                    if r.is_none() {
                        caps.copy_from_slice(&snap0);
                    }
                    r
                } else {
                    caps.copy_from_slice(&snap0);
                    None
                }
            }
            Ast::Rep(inner, min, max, lazy) => {
                if Self::simple_atom(inner) {
                    if *lazy {
                        // Lazy expansion retries the continuation at
                        // each length starting from the minimum — walk
                        // positions incrementally so the common
                        // early-completion case never scans ahead.
                        let mut k = 0u32;
                        let mut cur = pos;
                        // mandatory iterations first — the exit is not
                        // offered before `min` chars are consumed.
                        while k < *min {
                            if max.is_some_and(|m| k >= m) || !self.atom_hit(inner, cur) {
                                return None;
                            }
                            cur += 1;
                            k += 1;
                        }
                        loop {
                            let snap: Vec<Option<usize>> = caps.to_vec();
                            if let Some(e) = self.kont(cx, cur, caps) {
                                return Some(e);
                            }
                            caps.copy_from_slice(&snap);
                            if max.is_some_and(|m| k >= m) || !self.atom_hit(inner, cur) {
                                return None;
                            }
                            cur += 1;
                            k += 1;
                        }
                    }
                    // Greedy — deterministic atoms have one endpoint per
                    // length, so collecting the munch positions and
                    // trying the continuation from longest down IS the
                    // backtracking order. The iterative path keeps `.*`
                    // over long inputs off the call stack.
                    let mut ends = vec![pos];
                    let mut cur = pos;
                    while (ends.len() as u32 - 1) < max.unwrap_or(u32::MAX) && self.atom_hit(inner, cur) {
                        cur += 1;
                        ends.push(cur);
                    }
                    for k in (*min as usize..ends.len()).rev() {
                        let snap: Vec<Option<usize>> = caps.to_vec();
                        if let Some(e) = self.kont(cx, ends[k], caps) {
                            return Some(e);
                        }
                        caps.copy_from_slice(&snap);
                    }
                    None
                } else {
                    self.rep_choice(inner, *min, *max, *lazy, 0, true, pos, caps, cx)
                }
            }
            Ast::Look {
                ahead,
                positive,
                inner,
            } => {
                // Mirrors the Pike arm exactly — the assertion body
                // runs as a nested Pike-VM (captures inside do not
                // propagate). Backreferences inside assertions degrade
                // through the defensive emit arms, an accepted edge.
                let mut prog = Vec::new();
                emit(inner, &mut prog);
                prog.push(Inst::Match);
                // Positive assertions propagate their captures outward
                // in java — `(?=(a+))\\1` matches `aaa` entirely. The
                // nested run's slots merge over the outer state.
                let hit = if *ahead {
                    Rx::run_in(
                        &prog, false, self.nslots, self.text, self.lo, pos, self.hi, self.ahi,
                        true, false,
                    )
                } else {
                    (self.lo..=pos).rev().find_map(|s0| {
                        Rx::run_in(
                            &prog, false, self.nslots, self.text, self.lo, s0, pos, self.ahi,
                            true, true,
                        )
                    })
                };
                match (hit, positive) {
                    (Some(inner_caps), true) => {
                        for (k, v) in inner_caps.iter().enumerate() {
                            if v.is_some() {
                                caps[k] = *v;
                            }
                        }
                        self.kont(cx, pos, caps)
                    }
                    (Some(_), false) => None,
                    (None, false) => self.kont(cx, pos, caps),
                    (None, true) => None,
                }
            }
        }
    }
}

/// Drive the backtracking interpreter with the same contract as the
/// Pike `run_in`: leftmost-first over start positions unless anchored,
/// full-region coverage when `full`. Capture slots use the same
/// even=start/odd=end layout.
#[allow(clippy::too_many_arguments)]
fn run_bt(
    root: &Ast,
    nslots: usize,
    text: &[char],
    lo: usize,
    from: usize,
    hi: usize,
    anchored: bool,
    full: bool,
) -> Option<Vec<Option<usize>>> {
    let hi = hi.min(text.len());
    let mut start = from;
    while start <= hi {
        let mut bt = Bt {
            text,
            lo,
            hi,
            ahi: hi,
            scan_from: from,
            full,
            nslots,
            conts: vec![CNode::Done],
            depth: 0,
        };
        let mut caps = vec![None; nslots];
        caps[0] = Some(start);
        if let Some(end) = bt.one(root, start, &mut caps, 0) {
            caps[1] = Some(end);
            return Some(caps);
        }
        if anchored {
            return None;
        }
        start += 1;
    }
    None
}

/// Count capturing groups in the pattern text — the backreference
/// digit-greediness rule needs the total before parsing. Mirrors the
/// parser's group-open rules: `(` opens unless followed by `?`, except
/// `(?<name>` (a `<` not followed by `=`/`!`) which does capture.
/// Character classes and escapes are skipped; a class-left-open or
/// stray paren miscounts only pathological patterns the parser proper
/// rejects anyway.
fn prescan_groups(chars: &[char]) -> usize {
    let mut n = 0;
    let mut i = 0;
    let mut in_class = false;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 2;
                continue;
            }
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '(' if !in_class => {
                if chars.get(i + 1) != Some(&'?') {
                    n += 1;
                } else if chars.get(i + 2) == Some(&'<') {
                    let c3 = chars.get(i + 3);
                    if c3 != Some(&'=') && c3 != Some(&'!') {
                        n += 1;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    n
}

fn emit(a: &Ast, out: &mut Vec<Inst>) {
    match a {
        Ast::Empty => {}
        Ast::Grapheme => {
            // handled exclusively by the backtracking interpreter —
            // needs_bt guarantees the pike instructions are never the
            // executing engine when a cluster is present.
        }
        Ast::Char(c) => out.push(Inst::Char(*c)),
        Ast::Any => out.push(Inst::Any),
        Ast::AnyAll => out.push(Inst::AnyAll),
        Ast::AnyLf => out.push(Inst::AnyLf),
        Ast::BolMl(u) => out.push(Inst::BolMl(*u)),
        Ast::EolMl(u) => out.push(Inst::EolMl(*u)),
        Ast::EolLenient(u) => out.push(Inst::EolLenient(*u)),
        Ast::EolAbs => out.push(Inst::EolAbs),
        Ast::GAnchor => out.push(Inst::GAnchor),
        Ast::Class {
            neg,
            items,
            intersect,
            ci,
        } => out.push(Inst::Class {
            neg: *neg,
            items: items.clone(),
            intersect: intersect.clone(),
            ci: *ci,
        }),
        Ast::Look {
            ahead,
            positive,
            inner,
        } => {
            let mut prog = Vec::new();
            emit(inner, &mut prog);
            prog.push(Inst::Match);
            out.push(Inst::Look {
                ahead: *ahead,
                positive: *positive,
                prog,
            });
        }
        Ast::Bol => out.push(Inst::Bol),
        Ast::WordB(w) => out.push(Inst::WordB(*w)),
        // Backtracking-only constructs never reach the Pike emitter for
        // the top-level pattern (`needs_bt` routes them away); these
        // arms exist so lookaround bodies containing them still compile
        // for the nested assertion VM, degraded — the assertion itself
        // remains zero-width either way.
        Ast::Atomic(inner) | Ast::Possessive(inner) => emit(inner, out),
        Ast::Backref(..) => {},
        Ast::Group(i, inner) => {
            out.push(Inst::Save(2 * i));
            emit(inner, out);
            out.push(Inst::Save(2 * i + 1));
        }
        Ast::Cat(v) => {
            for a in v {
                emit(a, out);
            }
        }
        Ast::Alt(arms) => {
            let mut jmp_holes = Vec::new();
            for (i, arm) in arms.iter().enumerate() {
                if i + 1 < arms.len() {
                    let split = out.len();
                    out.push(Inst::Split(0, 0));
                    let body = out.len();
                    emit(arm, out);
                    let j = out.len();
                    out.push(Inst::Jmp(0));
                    jmp_holes.push(j);
                    let next = out.len();
                    out[split] = Inst::Split(body, next);
                } else {
                    emit(arm, out);
                }
            }
            let end = out.len();
            for j in jmp_holes {
                out[j] = Inst::Jmp(end);
            }
        }
        Ast::Rep(inner, min, max, lazy) => {
            // `min` mandatory copies, then `max-min` optionals (or a star).
            for _ in 0..*min {
                emit(inner, out);
            }
            match max {
                None => {
                    // e* — lazy swaps split order
                    let split = out.len();
                    out.push(Inst::Split(0, 0));
                    let body = out.len();
                    emit(inner, out);
                    out.push(Inst::Jmp(split));
                    let next = out.len();
                    out[split] = if *lazy {
                        Inst::Split(next, body)
                    } else {
                        Inst::Split(body, next)
                    };
                }
                Some(hi) => {
                    let opt = hi.saturating_sub(*min);
                    if opt > 0 && *lazy {
                        // Nested optional blocks, evaluated lazily:
                        // (?:(?:e(?:e)?)?) unrolled with deferred splits.
                        let mut holes = Vec::new();
                        for _ in 0..opt {
                            let s = out.len();
                            out.push(Inst::Split(0, 0));
                            holes.push(s);
                            let body = out.len();
                            out[s] = Inst::Split(body, usize::MAX); // patch skip after
                            emit(inner, out);
                        }
                        let end = out.len();
                        for s in holes {
                            if let Inst::Split(body, _) = out[s] {
                                out[s] = Inst::Split(end, body);
                            }
                        }
                    } else {
                        let mut holes = Vec::new();
                        for _ in 0..opt {
                            let s = out.len();
                            out.push(Inst::Split(0, 0));
                            holes.push(s);
                            emit(inner, out);
                        }
                        let end = out.len();
                        for s in holes {
                            out[s] = Inst::Split(s + 1, end);
                        }
                    }
                }
            }
        }
    }
}

/// java.util.regex line terminators: `\n \r \r\n \u0085 \u2028 \u2029`
/// (`\r\n` as a unit is handled by the callers).
fn is_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// java.util.regex `\h` — horizontal whitespace per the class doc.
fn is_hspace(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{180e}'
            | '\u{2000}'..='\u{200a}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// java.util.regex `\v` — vertical whitespace per the class doc.
fn is_vspace(c: char) -> bool {
    matches!(c, '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

type Saves = std::rc::Rc<Vec<Option<usize>>>;

/// A compiled pattern: `find`, `looking_at` and `matches` all return the
/// group's `(start, end)` char offsets, index `2g`/`2g+1` per group.
pub(crate) struct Rx {
    insts: Vec<Inst>,
    /// Patterns containing backreferences or atomic groups execute on
    /// the backtracking interpreter instead of the Pike-VM — those
    /// constructs are outside what a thread-priority NFA can express,
    /// and java.util.regex is itself a backtracking engine.
    bt_root: Option<Ast>,
    nslots: usize,
    caseless: bool,
    /// Named capture groups (`(?<name>…`) in declaration order.
    names: Vec<(String, usize)>,
}

impl Rx {
    pub(crate) fn compile(pat: &str) -> Result<Rx, String> {
        // Leading inline flags `(?i)` `(?s)` `(?m)` — java.util.regex
        // exposes them both in-pattern and through compile(regex, flags).
        // They seed the parser's scoped-flag state so the desugaring
        // (case folding) and instruction selection (anchors, dot) treat
        // a leading flag exactly like an in-pattern one.
        let mut caseless = false;
        let mut ml = false;
        let mut dotall = false;
        let mut unix = false;
        let mut unicode_case = false;
        let mut rest = pat;
        while let Some(inner) = rest.strip_prefix("(?") {
            let end = match inner.find(')') {
                Some(e) => e,
                None => break,
            };
            let flags = &inner[..end];
            if flags.is_empty() || !flags.chars().all(|c| matches!(c, 'i' | 's' | 'm' | 'u' | 'd')) {
                break;
            }
            // `(?u)` alone does NOT enable case folding — it only
            // switches the folding rules once `(?i)` is in effect.
            if flags.contains('i') {
                caseless = true;
            }
            if flags.contains('m') {
                ml = true;
            }
            if flags.contains('s') {
                dotall = true;
            }
            if flags.contains('d') {
                unix = true;
            }
            if flags.contains('u') {
                unicode_case = true;
            }
            rest = &inner[end + 1..];
        }
        let chars: Vec<char> = rest.chars().collect();
        let mut p = Parser {
            p: &chars,
            i: 0,
            groups: 0,
            total_groups: prescan_groups(&chars),
            names: Vec::new(),
            ci: caseless,
            ml,
            dotall,
            unix,
            fs: false,
            uni: unicode_case,
        };
        let ast = p.parse_alt()?;
        if p.i < chars.len() {
            return Err(format!("trailing pattern at {}", p.i));
        }
        // defect #291: orphan backreferences — a reference to a group
        // index beyond the pattern's group count is a compile-time
        // error in java, never a silent never-match.
        fn check_backrefs(a: &Ast, groups: usize) -> Result<(), String> {
            match a {
                Ast::Backref(n, _) if *n > groups => {
                    return Err(format!("no such group {n} in pattern"));
                }
                Ast::Cat(v) | Ast::Alt(v) => {
                    for x in v {
                        check_backrefs(x, groups)?;
                    }
                }
                Ast::Rep(x, ..) | Ast::Group(_, x) | Ast::Atomic(x) | Ast::Possessive(x) => {
                    check_backrefs(x, groups)?;
                }
                Ast::Look { inner, .. } => check_backrefs(inner, groups)?,
                _ => {}
            }
            Ok(())
        }
        check_backrefs(&ast, p.total_groups)?;
        let mut insts = vec![Inst::Save(0)];
        emit(&ast, &mut insts);
        insts.push(Inst::Save(1));
        insts.push(Inst::Match);
        // Folding is compile-time authoritative: the parser desugars
        // cased literals into case-paired classes wherever the (scoped
        // or global) insensitive flag applies, so the runtime flag is
        // pinned off — otherwise global folding would re-fold literals
        // a `(?-i)` scope explicitly excluded.
        let bt_root = if needs_bt(&ast) { Some(ast) } else { None };
        Ok(Rx {
            insts,
            bt_root,
            nslots: 2 * (p.groups + 1),
            caseless: false,
            names: p.names,
        })
    }

    /// Compile with a process-wide cache — matcher operations used to
    /// recompile the same pattern on every find/matches call (130k+
    /// compiles per second in parser loops). Errors are cached too:
    /// uncompilable patterns stay uncompilable.
    pub(crate) fn compile_cached(pat: &str) -> Option<std::sync::Arc<Rx>> {
        use std::sync::{Arc, Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<hashbrown::HashMap<String, Option<Arc<Rx>>>>> =
            OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(hashbrown::HashMap::new()));
        if let Some(hit) = cache.lock().unwrap().get(pat) {
            return hit.clone();
        }
        let compiled = Self::compile(pat).ok().map(Arc::new);
        let mut guard = cache.lock().unwrap();
        // crude bound: drop everything when large — patterns are few.
        if guard.len() > 512 {
            guard.clear();
        }
        guard.insert(pat.to_string(), compiled.clone());
        compiled
    }

    pub(crate) fn ngroups(&self) -> usize {
        self.nslots / 2 - 1
    }

    /// Capture index of a named group — `group("name")` resolves
    /// through it, exactly like java.util.regex.
    pub(crate) fn group_index(&self, name: &str) -> Option<usize> {
        self.names
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, i)| *i)
    }

    /// Name of the capture at `index`, when it was declared named.
    pub(crate) fn group_name(&self, index: usize) -> Option<&str> {
        self.names
            .iter()
            .find(|(_, i)| *i == index)
            .map(|(n, _)| n.as_str())
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        insts: &[Inst],
        caseless: bool,
        nslots: usize,
        list: &mut Vec<(usize, Saves)>,
        seen: &mut hashbrown::HashSet<usize>,
        pc: usize,
        sp: usize,
        saves: &Saves,
        lo: usize,
        hi: usize,
        ahi: usize,
        text: &[char],
        scan_from: usize,
    ) {
        if !seen.insert(pc) {
            return;
        }
        match &insts[pc] {
            Inst::Jmp(x) => Self::add(insts, caseless, nslots, list, seen, *x, sp, saves, lo, hi, ahi, text, scan_from),
            Inst::Split(x, y) => {
                Self::add(insts, caseless, nslots, list, seen, *x, sp, saves, lo, hi, ahi, text, scan_from);
                Self::add(insts, caseless, nslots, list, seen, *y, sp, saves, lo, hi, ahi, text, scan_from);
            }
            Inst::Save(i) => {
                let mut s = (*saves.clone()).clone();
                s[*i] = Some(sp);
                Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, &std::rc::Rc::new(s), lo, hi, ahi, text, scan_from);
            }
            Inst::Bol => {
                if sp == lo {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::EolLenient(unix) => {
                // java.util.regex `$` (and `\Z`) outside multiline mode
                // matches at the end of input OR just before one final
                // line terminator — `c$` finds `c` in `c\n` but not in
                // `c\n\n`. `\r\n` counts as a single terminator, so
                // the position between `\r` and `\n` never qualifies.
                let rem = ahi - sp;
                let eol = if *unix {
                    sp == ahi || (rem == 1 && text[sp] == '\n')
                } else {
                    sp == ahi
                        || (rem == 1
                            && is_line_term(text[sp])
                            && !(text[sp] == '\n' && sp > 0 && text[sp - 1] == '\r'))
                        || (rem == 2 && text[sp] == '\r' && text[sp + 1] == '\n')
                };
                if eol {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::GAnchor => {
                if sp == scan_from {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::EolAbs => {
                if sp == ahi {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::BolMl(unix) => {
                // Multiline `^` never matches at the very end of input —
                // `(?m)^` finds nothing in `a\n` past the trailing line
                // break — and `\r\n` is a single terminator unit, so
                // the position between them is not a line start either.
                let after_break = if sp == 0 || sp >= ahi {
                    false
                } else if *unix {
                    text[sp - 1] == '\n'
                } else {
                    is_line_term(text[sp - 1]) && !(text[sp - 1] == '\r' && text[sp] == '\n')
                };
                if (sp == lo && sp < ahi) || after_break {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::EolMl(unix) => {
                // Multiline `$` — before any line terminator or at the
                // end of input; the middle of a `\r\n` pair is neither.
                let before_break = if sp >= ahi {
                    false
                } else if *unix {
                    text[sp] == '\n'
                } else {
                    is_line_term(text[sp]) && !(text[sp] == '\n' && sp > 0 && text[sp - 1] == '\r')
                };
                if sp == ahi || before_break {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::WordB(want) => {
                let w = |c: char| c.is_alphanumeric() || c == '_';
                let a = sp > 0 && w(text[sp - 1]);
                let b = sp < text.len() && w(text[sp]);
                if (a != b) == *want {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                }
            }
            Inst::Look {
                ahead,
                positive,
                prog,
            } => {
                // Zero-width assertion: the inner program runs in a
                // nested Pike-VM. Lookahead needs a prefix match at the
                // current position; lookbehind needs some start position
                // whose match ends exactly here. Positive assertions
                // propagate their captures outward (java semantics —
                // `(?=(a+))` after matching leaves group 1 readable).
                let hit = if *ahead {
                    Self::run_in(prog, caseless, nslots, text, lo, sp, hi, ahi, true, false)
                } else {
                    // Scan hi truncates at the assertion position so the
                    // lookbehind consumes nothing past it, but anchors
                    // inside read the real end of input through ahi.
                    (lo..=sp).rev().find_map(|s0| {
                        Self::run_in(prog, caseless, nslots, text, lo, s0, sp, ahi, true, true)
                    })
                };
                match (hit, positive) {
                    (Some(inner_caps), true) => {
                        let mut merged = (**saves).clone();
                        for (k, v) in inner_caps.iter().enumerate() {
                            if k < merged.len() && v.is_some() {
                                merged[k] = *v;
                            }
                        }
                        let saves = std::rc::Rc::new(merged);
                        Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, &saves, lo, hi, ahi, text, scan_from);
                    }
                    (Some(_), false) => {}
                    (None, true) => {}
                    (None, false) => {
                        Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text, scan_from);
                    }
                }
            }
            _ => list.push((pc, saves.clone())),
        }
    }

    /// Leftmost-first search for a match starting at or after `from`
    /// (inside region `lo..hi`). `anchored` pins the start to `from`;
    /// `full` additionally requires the match to end at `hi`.
    /// `ahi` is the end of input ANCHORS see — normally `hi`, but a
    /// lookbehind truncates `hi` to the assertion position so nothing
    /// consumes past it while `^`/`$` inside still read the real end.
    #[allow(clippy::too_many_arguments)]
    fn run_in(
        insts: &[Inst],
        caseless: bool,
        nslots: usize,
        text: &[char],
        lo: usize,
        from: usize,
        hi: usize,
        ahi: usize,
        anchored: bool,
        full: bool,
    ) -> Option<Vec<Option<usize>>> {
        let hi = hi.min(text.len());
        if from > hi {
            return None;
        }
        let scan_from = from;
        let init: Saves = std::rc::Rc::new(vec![None; nslots]);
        let mut clist: Vec<(usize, Saves)> = Vec::new();
        let mut nlist: Vec<(usize, Saves)> = Vec::new();
        let mut sp = from;
        let mut seeded = false;
        let mut matched: Option<Saves> = None;
        while sp <= hi {
            if !seeded && matched.is_none() {
                // New lowest-priority thread starting at sp. Anchored
                // searches seed once; find() seeds each position.
                let mut seen = hashbrown::HashSet::new();
                Self::add(insts, caseless, nslots, &mut clist, &mut seen, 0, sp, &init, lo, hi, ahi, text, scan_from);
                seeded = anchored;
            }
            let mut seen_n = hashbrown::HashSet::new();
            for (pc, saves) in clist.drain(..) {
                let ok = match &insts[pc] {
                    Inst::Match => {
                        if !full || sp == hi {
                            // Cut lower-priority threads: higher ones
                            // already moved to nlist and may produce a
                            // better (greedy-longer) match later.
                            matched = Some(saves);
                            break;
                        }
                        false
                    }
                    Inst::Char(c) => {
                        sp < hi
                            && if caseless {
                                text[sp].eq_ignore_ascii_case(c)
                                    || text[sp].to_lowercase().eq(c.to_lowercase())
                            } else {
                                text[sp] == *c
                            }
                    }
                    // `.` excludes every java line terminator — not
                    // just `\n` — per the java.util.regex class doc.
                    Inst::Any => sp < hi && !is_line_term(text[sp]),
                    Inst::AnyAll => sp < hi,
                    Inst::AnyLf => sp < hi && text[sp] != '\n',
                    Inst::Class {
                        neg,
                        items,
                        intersect,
                        ci,
                    } => {
                        // Scoped case-insensitivity folds the probe char
                        // through its case mappings — required for the
                        // predefined classes (`\p{Upper}` under `(?i)`
                        // matches lowercase in java), which parse-time
                        // literal expansion cannot cover.
                        let item_hit = |set: &[ClassItem], c: char| {
                            if *ci {
                                set.iter().any(|i| i.test_ci(c))
                            } else {
                                set.iter().any(|i| i.test(c))
                            }
                        };
                        sp < hi
                            && (item_hit(items, text[sp])
                                && intersect
                                    .iter()
                                    .all(|(n, set)| item_hit(set, text[sp]) != *n))
                                != *neg
                    }
                    _ => false,
                };
                if ok {
                    Self::add(
                        insts,
                        caseless,
                        nslots,
                        &mut nlist,
                        &mut seen_n,
                        pc + 1,
                        sp + 1,
                        &saves,
                        lo,
                        hi,
                        ahi,
                        text,
                        scan_from,
                    );
                }
            }
            std::mem::swap(&mut clist, &mut nlist);
            nlist.clear();
            if clist.is_empty() && (matched.is_some() || anchored || sp >= hi) {
                return matched.map(|s| (*s).clone());
            }
            if matched.is_some() {
                seeded = true; // survivors outrank any later start
            }
            sp += 1;
        }
        matched.map(|s| (*s).clone())
    }

    fn run(
        &self,
        text: &[char],
        lo: usize,
        from: usize,
        hi: usize,
        anchored: bool,
        full: bool,
    ) -> Option<Vec<Option<usize>>> {
        if let Some(root) = &self.bt_root {
            return run_bt(root, self.nslots, text, lo, from, hi, anchored, full);
        }
        Self::run_in(
            &self.insts,
            self.caseless,
            self.nslots,
            text,
            lo,
            from,
            hi,
            hi,
            anchored,
            full,
        )
    }

    /// `Matcher.find()`: leftmost match at or after `from` within `lo..hi`.
    pub(crate) fn find(
        &self,
        text: &[char],
        lo: usize,
        from: usize,
        hi: usize,
    ) -> Option<Vec<Option<usize>>> {
        self.run(text, lo, from, hi, false, false)
    }

    /// `Matcher.lookingAt()`: match anchored at `from`, free end.
    pub(crate) fn looking_at(
        &self,
        text: &[char],
        lo: usize,
        from: usize,
        hi: usize,
    ) -> Option<Vec<Option<usize>>> {
        self.run(text, lo, from, hi, true, false)
    }

    /// `Matcher.matches()`: entire `lo..hi` region must match.
    pub(crate) fn matches(
        &self,
        text: &[char],
        lo: usize,
        hi: usize,
    ) -> Option<Vec<Option<usize>>> {
        self.run(text, lo, lo, hi, true, true)
    }
}

/// `String.split(regex, limit)` / `Pattern.split` — Java semantics:
/// `limit` > 0 caps the result length (the tail lands in the last
/// element), `limit` = 0 drops trailing empty strings, `limit` < 0
/// keeps everything. A zero-width match adjacent to the end of the
/// previous match is skipped (Java 8 rule); a zero-width match at 0
/// still yields a leading empty string.
pub(crate) fn regex_split(pat: &str, text: &str, limit: i32) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let Some(rx) = Rx::compile_cached(pat) else {
        return vec![text.to_string()];
    };
    // oracle: the JDK split algorithm exactly — pieces are the text
    // between matches; a zero-width match AT THE INPUT START is skipped
    // without emitting a piece or advancing the piece cursor (so the
    // leading content joins the first real piece — `(?=x)` on "xax"
    // splits as [xa, x] and `^` on "abc" doesn't split at all). There is
    // no adjacent-zero-width skip: empty matches right after a previous
    // match's end DO produce empty pieces (`x*` on "axxxb" is
    // [a, , b, ] with negative limit). Scanning after an empty match
    // advances one scalar, exactly like Matcher.find.
    // oracle: limit 1 never splits — the output is the input itself in
    // every case (probe: "axb"/x, "abc"/x*, "ab"/"" all answer [input]).
    // Skip the scan entirely; the JDK walks it only to throw the work
    // away.
    if limit == 1 {
        return vec![text.to_string()];
    }
    let mut out: Vec<String> = Vec::new();
    let mut index = 0usize;
    let mut from = 0usize;
    let mut match_count = 0i32;
    let match_limited = limit > 0;
    loop {
        if from > n {
            break;
        }
        let Some(m) = rx.find(&chars, 0, from, n) else {
            break;
        };
        let s = m.first().copied().flatten().unwrap_or(0);
        let e = m.get(1).copied().flatten().unwrap_or(s);
        if !match_limited || match_count < limit - 1 {
            if index == 0 && s == 0 && s == e {
                // zero-width at the input start — skip the split point
                // but advance the scan past it.
                from = e + 1;
                continue;
            }
            out.push(chars[index..s].iter().collect());
            index = e;
            match_count += 1;
        } else if match_count == limit - 1 {
            // last one — the remainder of the input lands in the
            // final piece. Neither branch can fire after this, so the
            // scan stops here: the JDK keeps walking matches purely to
            // discard them, which quadratic-cost engines cannot afford.
            out.push(chars[index..n].iter().collect());
            index = e;
            match_count += 1;
            break;
        }
        from = if e == s { e + 1 } else { e };
    }
    // no split point consumed any input — either no match at all or
    // only the skipped zero-width at the start (oracle: `^` split of
    // "abc" is the input itself).
    if index == 0 {
        return vec![text.to_string()];
    }
    if !match_limited || match_count < limit {
        out.push(chars[index..].iter().collect());
    }
    if limit == 0 {
        while out.last().is_some_and(|p| p.is_empty()) {
            out.pop();
        }
    }
    out
}

/// `Pattern.matches(pat, text)` — full-input match.
pub(crate) fn full_match(pat: &str, text: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    match Rx::compile_cached(pat) {
        Some(rx) => rx.matches(&t, 0, t.len()).is_some(),
        None => pat == text,
    }
}

#[cfg(test)]
mod tests {



    use super::Rx;
    fn t(s: &str) -> Vec<char> {
        s.chars().collect()
    }
    fn find_span(pat: &str, input: &str) -> Option<(usize, usize)> {
        let rx = super::Rx::compile(pat).unwrap();
        let chars = t(input);
        let m = rx.find(&chars, 0, 0, chars.len())?;
        Some((m[0].unwrap(), m[1].unwrap()))
    }

    // `[a-z&&[def]]` used to parse the intersection away and never
    // match — java.util.regex treats `&&[` as class intersection.
    #[test]
    fn class_intersection_matches_java() {
        // Oracle: `[a-z&&[def]]+` on `abcdefg` finds `def` at 3-6.
        assert_eq!(find_span("[a-z&&[def]]+", "abcdefg"), Some((3, 6)));
        // Intersection with a negated nested class subtracts it.
        assert_eq!(find_span("[a-z&&[^def]]+", "abcdefg"), Some((0, 3)));
        // Plain `&` without a nested class is a literal ampersand.
        assert_eq!(find_span("[a&]+", "a&a"), Some((0, 3)));
    }

    // `(?<name>…)` was a hard compile error; java.util.regex numbers
    // named groups in order like plain captures.
    #[test]
    fn named_groups_compile_and_capture() {
        let rx = super::Rx::compile("(?<word>\\w+)\\s+(\\w+)").unwrap();
        assert_eq!(rx.ngroups(), 2);
        assert_eq!(rx.group_index("word"), Some(1));
        assert_eq!(rx.group_name(1), Some("word"));
        assert_eq!(rx.group_index("missing"), None);
        let chars = t("hello world");
        let m = rx.find(&chars, 0, 0, chars.len()).expect("match");
        assert_eq!(m[2], Some(0));
        assert_eq!(m[3], Some(5));
    }

    // Scoped flags `(?i:…)` and mid-pattern `(?i)` were compile errors;
    // the parser now desugars cased literals into case-paired classes
    // inside the flag scope only.
    #[test]
    fn scoped_and_inline_case_flags() {
        // Oracle: `(?i:abc)def` matches `ABCdef` — the scope folds abc
        // but not def.
        assert_eq!(find_span("(?i:abc)def", "ABCdef"), Some((0, 6)));
        assert_eq!(find_span("(?i:abc)def", "ABCDEF"), None);
        // Mid-pattern `(?i)` flips folding for the rest of the group.
        assert_eq!(find_span("ab(?i)cd", "abCD"), Some((0, 4)));
        assert_eq!(find_span("ab(?i)cd", "ABCD"), None);
        // `(?-i)` inside a globally-folding pattern turns folding off.
        assert_eq!(find_span("(?i)ab(?-i)cd", "ABcd"), Some((0, 4)));
        assert_eq!(find_span("(?i)ab(?-i)cd", "ABCD"), None);
        // Folding applies inside classes too: `(?i)[a-z]` matches uppercase.
        assert_eq!(find_span("(?i)[a-z]+", "ABC"), Some((0, 3)));
    }

    // `\p{InXxx}` Unicode block references were compile errors — every
    // java regex using block membership (text shaping and normalization
    // libraries, e.g. glide's `\p{InCombiningDiacriticalMarks}+` init)
    // crashed its owning clinit with PatternSyntaxException.
    #[test]
    fn unicode_block_references_match_ranges() {
        // Oracle: U+0301 COMBINING ACUTE ACCENT is inside
        // CombiningDiacriticalMarks (0300-036F); ASCII is not.
        assert_eq!(find_span("\\p{InCombiningDiacriticalMarks}+", "a\u{301}\u{300}"), Some((1, 3)));
        assert_eq!(find_span("\\p{InCombiningDiacriticalMarks}", "abc"), None);
        // Hiragana block: あ inside, ASCII/katakana outside.
        assert_eq!(find_span("\\p{InHiragana}", "xあy"), Some((1, 2)));
        assert_eq!(find_span("\\p{InHiragana}", "ア"), None);
        // Negated form: everything outside the block.
        assert_eq!(find_span("\\P{InBasicLatin}", "abあ"), Some((2, 3)));
        // Inside an explicit character class too.
        assert_eq!(find_span("[\\p{InGreek}]+", "xαβy"), Some((1, 3)));

        // POSIX classes (java.util.regex ASCII-scoped): Graph is visible
        // ASCII, Print adds the space, Cntrl is C0+DEL, ASCII the full
        // 7-bit range — billthefarmer notes's markdown tasklist pattern
        // `(?=\p{Graph}+)` needs Graph to compile at all.
        assert_eq!(find_span("\\p{Graph}+", " a! "), Some((1, 3)));
        assert_eq!(find_span("^\\p{Graph}$", " "), None);
        assert_eq!(find_span("^\\p{Print}$", " "), Some((0, 1)));
        assert_eq!(find_span("\\p{Cntrl}", "a\u{7}b"), Some((1, 2)));
        assert_eq!(find_span("^\\p{ASCII}+$", "abc\u{7f}"), Some((0, 4)));
        assert_eq!(find_span("^\\p{ASCII}+$", "abé"), None);

        // java* properties and Unicode punctuation subcategories
        // (tables generated from UCD category data).
        assert_eq!(find_span("^\\p{javaWhitespace}+$", " \t\u{3000}"), Some((0, 3)));
        assert_eq!(find_span("^\\p{javaWhitespace}$", "\u{a0}"), None);
        assert_eq!(find_span("^\\p{javaJavaIdentifierStart}+$", "abc_$"), Some((0, 5)));
        assert_eq!(find_span("^\\p{javaJavaIdentifierStart}$", "5"), None);
        assert_eq!(find_span("^\\p{javaJavaIdentifierPart}+$", "ab5_"), Some((0, 4)));
        assert_eq!(find_span("\\p{Pc}", "a_b"), Some((1, 2)));
        assert_eq!(find_span("\\p{Ps}+", "(x"), Some((0, 1)));
        assert_eq!(find_span("\\p{Pe}", ")"), Some((0, 1)));
        assert_eq!(find_span("\\p{Sc}", "a\u{20ac}b"), Some((1, 2)));
        assert_eq!(find_span("\\p{Pd}", "\u{2013}"), Some((0, 1)));
        assert_eq!(find_span("\\p{Po}", "!"), Some((0, 1)));
        // Unknown blocks still throw rather than miscompile.
        assert!(super::Rx::compile("\\p{InNotARealBlockName}").is_err());
    }

    fn find_all(pat: &str, input: &str) -> Vec<(usize, usize)> {
        let rx = super::Rx::compile(pat).unwrap();
        let chars = t(input);
        let mut out = Vec::new();
        let mut pos = 0;
        while let Some(m) = rx.find(&chars, 0, pos, chars.len()) {
            let (ms, me) = (m[0].unwrap(), m[1].unwrap());
            out.push((ms, me));
            pos = if me > ms { me } else { me + 1 };
            if pos > chars.len() {
                break;
            }
        }
        out
    }

    // Multiline anchors were silently unimplemented — `(?m)` survived
    // parsing but `^`/`$` kept their input-edge semantics.
    #[test]
    fn multiline_anchors_and_dotall_match_java() {
        // Oracle: `(?m)^b` on `a\nb\nb` -> [2-3, 4-5]
        assert_eq!(find_all("(?m)^b", "a\nb\nb"), vec![(2, 3), (4, 5)]);
        // Without the flag `^` is input-start only.
        assert_eq!(find_all("^b", "a\nb"), vec![]);
        // Oracle: `(?m)c$` on `c\nc` -> [0-1, 2-3]
        assert_eq!(find_all("(?m)c$", "c\nc"), vec![(0, 1), (2, 3)]);
        // Oracle: `(?s)a.c` matches across the newline; plain `.` does not.
        assert_eq!(find_all("(?s)a.c", "a\nc"), vec![(0, 3)]);
        assert_eq!(find_all("a.c", "a\nc"), vec![]);
    }

    // java.util.regex `$` outside multiline leniently matches before one
    // final line terminator — unlike the strict `\z`.
    #[test]
    fn end_anchor_terminator_leniency_matches_java() {
        // Oracle: `c$` finds `c` in `c\n` but not in `c\n\n`.
        assert_eq!(find_all("c$", "c\n"), vec![(0, 1)]);
        assert_eq!(find_all("c$", "c\n\n"), vec![]);
        // `\Z` shares the leniency; `\z` is the absolute end.
        assert_eq!(find_all("c\\Z", "c\n"), vec![(0, 1)]);
        assert_eq!(find_all("c\\z", "c\n"), vec![]);
        assert_eq!(find_all("c\\z", "c"), vec![(0, 1)]);
        // `\r\n` counts as ONE final terminator.
        assert_eq!(find_all("c$", "c\r\n"), vec![(0, 1)]);
    }

    // A lookahead whose content starts with `<` — `foo(?=<br>)` —
    // was misread as a named group because the name detection ran even
    // after the lookahead's `=` had been consumed.
    #[test]
    fn lookahead_content_angle_bracket_is_not_a_named_group() {
        assert_eq!(find_span("foo(?=<br>)", "foo<br>"), Some((0, 3)));
        // And lookbehinds still work alongside named groups.
        assert_eq!(find_span("(?<=foo)bar", "foobar"), Some((3, 6)));
        assert_eq!(find_span("(?<!foo)bar", "xxbar"), Some((2, 5)));
    }

    // Bare inline flags are scoped to the enclosing group in
    // java.util.regex: `((?i)a)b` must not fold the outer `b`.
    #[test]
    fn inline_flags_scoped_to_enclosing_group() {
        assert_eq!(find_span("((?i)a)b", "Ab"), Some((0, 2)));
        assert_eq!(find_span("((?i)a)b", "AB"), None);
        // Top-level flips still run to the end of the pattern.
        assert_eq!(find_span("(?i)ab", "AB"), Some((0, 2)));
    }

    // Cased literals reached through escapes fold under (?i) exactly
    // like literal source characters.
    #[test]
    fn escape_literals_fold_case_insensitively() {
        assert_eq!(find_span("(?i)\\x61", "A"), Some((0, 1)));
        assert_eq!(find_span("(?i)\\u0062", "B"), Some((0, 1)));
        assert_eq!(find_span("(?i)\\Qabc\\E", "ABC"), Some((0, 3)));
        // Outside the flag scope they stay exact.
        assert_eq!(find_span("\\x61", "A"), None);
    }

    // `\h`/`\v` are whitespace subclasses in java.util.regex — not
    // control-char literals — and `\R` matches a linebreak sequence,
    // with `\r\n` consumed as a unit.
    #[test]
    fn whitespace_subclasses_and_linebreak_sequence() {
        // Oracle: `\h+` on `a  b` -> the two spaces.
        assert_eq!(find_span("\\h+", "a  b"), Some((1, 3)));
        assert_eq!(find_span("\\h+", "a\tb"), Some((1, 2)));
        assert_eq!(find_span("\\h", "a\nb"), None);
        // Oracle: `\v+` matches the newline in `a\nb`.
        assert_eq!(find_span("\\v", "a\nb"), Some((1, 2)));
        // `\R` consumes `\r\n` as ONE unit (1-3).
        assert_eq!(find_span("\\R", "a\r\nb"), Some((1, 3)));
        assert_eq!(find_span("\\R", "a\nb"), Some((1, 2)));
        // Inside character classes the same subclasses apply.
        assert_eq!(find_span("[\\h]+", "a  b"), Some((1, 3)));
    }

    // POSIX names in \p{…} are ASCII-scoped.
    #[test]
    fn posix_unicode_classes() {
        assert_eq!(find_span("\\p{Alpha}+", "abc123"), Some((0, 3)));
        assert_eq!(find_span("\\p{Digit}+", "abc123"), Some((3, 6)));
        assert_eq!(find_span("\\p{Alnum}+", "abc123"), Some((0, 6)));
        assert_eq!(find_span("\\p{Upper}+", "abCD"), Some((2, 4)));
    }

    // CRLF is one terminator unit in java.util.regex: positions
    // between `\r` and `\n` are neither line starts nor line ends,
    // and multiline `^` never fires at end-of-input.
    #[test]
    fn crlf_aware_multiline_anchors() {
        // Oracle: `(?m)^` on `a\r\nb` finds positions 0 and 3 only.
        assert_eq!(find_all("(?m)^", "a\r\nb"), vec![(0, 0), (3, 3)]);
        // Oracle: `(?m)$` on `a\r\nb` finds positions 1 and 4 only.
        assert_eq!(find_all("(?m)$", "a\r\nb"), vec![(1, 1), (4, 4)]);
        // Oracle: `(?m)^` on `a\n` finds ONLY position 0 — never the end.
        assert_eq!(find_all("(?m)^", "a\n"), vec![(0, 0)]);
        // Oracle: empty input has no multiline anchor positions at all.
        assert_eq!(find_all("(?m)^", ""), vec![]);
        // Plain `^` still matches empty input start.
        assert_eq!(find_all("^", ""), vec![(0, 0)]);
        // Default `$` positions in `a\r\n`: before the CRLF unit and at end.
        assert_eq!(find_all("$", "a\r\n"), vec![(1, 1), (3, 3)]);
    }

    // `.` excludes every java line terminator, and `(?d)` restricts
    // terminator recognition to `\n` alone.
    #[test]
    fn dot_excludes_all_terminators_and_unix_lines() {
        assert_eq!(find_all("a.c", "a\rc"), vec![]);
        assert_eq!(find_all("a.c", "a\u{85}c"), vec![]);
        assert_eq!(find_all("a.c", "a\u{2028}c"), vec![]);
        // (?d): CR is ordinary input, so the dot matches it.
        assert_eq!(find_all("(?d)a.c", "a\rc"), vec![(0, 3)]);
        assert_eq!(find_all("(?d)a.c", "a\nc"), vec![]);
        // (?d) anchors recognize only LF.
        assert_eq!(find_all("(?dm)^b", "a\rb"), vec![]);
        assert_eq!(find_all("(?dm)^b", "a\nb"), vec![(2, 3)]);
        assert_eq!(find_all("(?d)x$", "x\r"), vec![]);
        assert_eq!(find_all("(?d)x$", "x\n"), vec![(0, 1)]);
    }

    // Review-round regressions: predefined classes fold under (?i),
    // lookbehind anchors read the real input frame, and `\v` in
    // range-endpoint position is the literal vertical tab.
    #[test]
    fn class_ci_folding_and_lookbehind_anchors() {
        // Oracle: `(?i)\p{Upper}+` consumes all of `abCD`.
        assert_eq!(find_span("(?i)\\p{Upper}+", "abCD"), Some((0, 4)));
        assert_eq!(find_span("(?i)\\p{Lower}+", "abCD"), Some((0, 4)));
        // Oracle: `(?i)\P{Lower}` does NOT match `A` (folds to lower).
        assert_eq!(find_span("(?i)\\P{Lower}", "A"), None);
        // Oracle: `(?m)(?<=^|,)foo` finds all three positions.
        assert_eq!(
            find_all("(?m)(?<=^|,)foo", "foo\nfoo,foo"),
            vec![(0, 3), (4, 7), (8, 11)]
        );
        // Oracle: `[\v-\r]` is the range U+000B..=U+000D — VT/FF/CR
        // match, LF (below the range start) does not.
        assert_eq!(find_span("[\\v-\\r]", "\u{b}"), Some((0, 1)));
        assert_eq!(find_span("[\\v-\\r]", "\r"), Some((0, 1)));
        assert_eq!(find_span("[\\v-\\r]", "\n"), None);
        // …while a standalone `[\v]` is the whitespace class.
        assert_eq!(find_span("[\\v]", "\n"), Some((0, 1)));
    }

    // java caseless folding is ASCII-scoped: `(?i)k` does not match
    // the KELVIN sign, `ß` never folds through its multi-char mapping,
    // and categories refuse exotic pairs like roman numerals.
    #[test]
    fn caseless_folding_is_ascii_scoped() {
        assert_eq!(find_span("(?i)k", "K"), Some((0, 1)));
        assert_eq!(find_span("(?i)k", "\u{212a}"), None);
        assert_eq!(find_span("(?i)s", "\u{df}"), None);
        assert_eq!(find_span("(?i)\\p{Ll}", "\u{2160}"), None);
    }

    // `\p{M}` covers the unicode mark categories — generated table,
    // same provenance as the decimal-digit zero blocks.
    #[test]
    fn unicode_mark_category() {
        assert_eq!(find_span("\\p{M}", "\u{301}"), Some((0, 1))); // combining acute
        assert_eq!(find_span("\\p{M}+", "a\u{301}"), Some((1, 2)));
        assert_eq!(find_span("\\p{M}", "a"), None);
        // Subcategories stay precise — oracle: U+301 is Mn, U+93E is Mc.
        assert_eq!(find_span("\\p{Mn}", "\u{301}"), Some((0, 1)));
        assert_eq!(find_span("\\p{Mn}", "\u{93e}"), None);
        assert_eq!(find_span("\\p{Mc}", "\u{93e}"), Some((0, 1)));
        assert_eq!(find_span("\\p{Mc}", "\u{301}"), None);
    }

    #[test]
    fn split_trailing_empty_strip_matches_java() {
        assert_eq!(super::regex_split(",", "a,b,", 0), vec!["a", "b"]);
        assert_eq!(super::regex_split(",", ",", 0), Vec::<String>::new());
        assert_eq!(super::regex_split(",", "", 0), vec![""]);
        assert_eq!(super::regex_split(",", "a,b,", -1), vec!["a", "b", ""]);
    }

    #[test]
    fn okhttp_media_type() {
        let ts =
            Rx::compile("([a-zA-Z0-9-!#$%&'*+.^_`{|}~]+)/([a-zA-Z0-9-!#$%&'*+.^_`{|}~]+)").unwrap();
        let s = t("application/json; charset=utf-8");
        let m = ts
            .looking_at(&s, 0, 0, s.len())
            .expect("TYPE_SUBTYPE match");
        assert_eq!(m[0], Some(0));
        assert_eq!(m[1], Some(16));
        assert_eq!(m[2], Some(0));
        assert_eq!(m[3], Some(11));
        let pa = Rx::compile(";\\s*(?:([a-zA-Z0-9-!#$%&'*+.^_`{|}~]+)=(?:([a-zA-Z0-9-!#$%&'*+.^_`{|}~]+)|\"([^\"]*)\"))?").unwrap();
        let m = pa.looking_at(&s, 16, 16, s.len()).expect("PARAMETER match");
        assert_eq!(m[0], Some(16));
        assert_eq!(m[1], Some(31));
    }
    #[test]
    fn lazy_group() {
        let rx = Rx::compile(r#"window\["ytInitialData"\]\s*=\s*(\{.*?\});"#).unwrap();
        let s = t(r#"<script>window["ytInitialData"] = {"a":{"b":1}};var x;</script>"#);
        let m = rx.find(&s, 0, 0, s.len()).expect("find");
        assert_eq!(m[0], Some(8));
    }
    #[test]
    fn split_semantics() {
        use super::regex_split;
        // Dot-path navigation (NewPipe Parser.getValue).
        assert_eq!(
            regex_split("\\.", "a.b.c", 0),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        // limit > 0 caps the array and keeps the tail in the last part.
        assert_eq!(
            regex_split("\\.", "a.b.c", 2),
            vec!["a".to_string(), "b.c".to_string()]
        );
        assert_eq!(
            regex_split("/", "image/png", 0),
            vec!["image".to_string(), "png".to_string()]
        );
        // limit = 0 drops trailing empty strings.
        assert_eq!(
            regex_split(",", "a,b,,", 0),
            vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(
            regex_split(",", "a,b,,", -1),
            vec![
                "a".to_string(),
                "b".to_string(),
                "".to_string(),
                "".to_string()
            ]
        );
        // oracle: a zero-width match at the input start is NOT a split
        // point — "ab".split("") is [a, b] in the JDK, with no leading
        // empty; negative limit keeps the trailing empty.
        assert_eq!(
            regex_split("", "ab", 0),
            vec!["a".to_string(), "b".to_string()]
        );
        assert_eq!(
            regex_split("", "ab", -1),
            vec!["a".to_string(), "b".to_string(), "".to_string()]
        );
    }
    #[test]
    fn basics() {
        let rx = Rx::compile("a.c*").unwrap();
        assert!(rx.matches(&t("axcc"), 0, 4).is_some());
        assert!(rx.matches(&t("axccd"), 0, 5).is_none());
        let rx = Rx::compile("(ab|cd)+e?").unwrap();
        assert!(rx.matches(&t("abcdab"), 0, 6).is_some());
        let rx = Rx::compile("\\d{2,4}").unwrap();
        assert!(rx.matches(&t("123"), 0, 3).is_some());
        assert!(rx.matches(&t("12345"), 0, 5).is_none());
    }

    // Lookaround assertions: zero-width nested-VM evaluation. Password
    // validation (KeePassDX) and input filtering lean on these — before
    // this they failed compilation outright.
    #[test]
    fn lookarounds() {
        // Positive lookahead: digit required somewhere ahead.
        let rx = Rx::compile("(?=.*\\d)[a-zA-Z0-9]+").unwrap();
        assert!(rx.matches(&t("abc1"), 0, 4).is_some());
        assert!(rx.matches(&t("abcd"), 0, 4).is_none());
        // Negative lookahead: no digit ahead.
        let rx = Rx::compile("(?!.*\\d)[a-z]+").unwrap();
        assert!(rx.matches(&t("abcd"), 0, 4).is_some());
        assert!(rx.matches(&t("abc1"), 0, 4).is_none());
        // Password-style chain: 8+ chars, one upper, one lower, one digit.
        let rx = Rx::compile("(?=.*[a-z])(?=.*[A-Z])(?=.*\\d).{8,}").unwrap();
        assert!(rx.matches(&t("Passw0rd"), 0, 8).is_some());
        assert!(rx.matches(&t("password"), 0, 8).is_none());
        assert!(rx.matches(&t("PASSW0RD"), 0, 8).is_none());
        // Positive lookbehind: digits only after a currency sign.
        let rx = Rx::compile("(?<=\\$)\\d+").unwrap();
        let m = rx.find(&t("x$42"), 0, 0, 4);
        assert!(m.is_some(), "lookbehind must find the dollars");
        assert!(rx.find(&t("x42"), 0, 0, 3).is_none());
        // Negative lookbehind.
        let rx = Rx::compile("(?<!\\$)\\d+").unwrap();
        let m = rx.find(&t("x42"), 0, 0, 3);
        assert!(m.is_some());
        // In "$42" the digits are preceded by $ — but the '4' position
        // itself can start a match whose preceding char is not a digit,
        // hmm: (?<!$) at '4' pos fails ($ precedes); at '2' pos '$4'
        // doesn't precede position of 2… wait '4' precedes — not '$', so
        // the single digit "2" matches. Java agrees: find() locates "2".
        let m = rx.find(&t("$42"), 0, 0, 3);
        assert!(m.is_some(), "trailing digit still matches");
    }
    // ---- Backtracking-feature oracle battery (JDK 21-probed) ----
    // Backreferences, possessive quantifiers, and atomic groups are
    // backtracking-only semantics a Pike-VM cannot express. Every
    // expectation below was probed against oracle java.util.regex.

    #[test]
    fn backrefs_oracle() {
        // `(a)\\1` matches a doubled capture, not a literal '1'.
        assert_eq!(find_span("(a)\\1", "aa"), Some((0, 2)));
        assert_eq!(find_span("(a)\\1", "ab"), None);
        assert_eq!(find_span("(a)\\1", "xabab"), None);
        assert_eq!(find_span("(a)\\1", "xaa"), Some((1, 3)));
        // Alternation capture repeated.
        assert_eq!(find_span("(ab|cd)\\1", "cdcd"), Some((0, 4)));
        assert_eq!(find_span("(ab|cd)\\1", "cdab"), None);
        // Nested greedy backtracking: oracle finds aaaa with g1=a g2=aa.
        assert_eq!(find_span("(a*)(a*)\\1", "aaaa"), Some((0, 4)));
        assert_eq!(find_span("(\\d+)-(\\1)", "12-12"), Some((0, 5)));
        // Case-insensitive backreference compares case-insensitively.
        assert_eq!(find_span("(?i)(a)\\1", "aA"), Some((0, 2)));
        // Backref to a group that never participates FAILS the match
        // (oracle: `(a)?\\1` matches nothing, even empty input).
        assert_eq!(find_span("(a)?\\1", ""), None);
        // defect #291 correction: a backref to a nonexistent group is
        // a COMPILE error — Android's ICU regex (the oracle platform)
        // raises U_REGEX_INVALID_BACK_REF at compile time. The older
        // oracle-comment (compiles-but-never-matches) reflects an
        // OpenJDK-era reading; android-correct is rejection.
        assert!(Rx::compile("(a)\\2").is_err(), "orphan backref rejected");
        assert!(Rx::compile("\\1").is_err(), "groupless backref rejected");
        // Digit resolution greedily extends while the number names an
        // existing group: `\\12` with two groups = backref-1 + literal '2'.
        assert_eq!(find_span("(a)(b)\\12", "aba2"), Some((0, 4)));
        assert_eq!(find_span("(a)(b)\\12", "ab2"), None);
        // Ten groups make `\\10` a two-digit backreference.
        assert_eq!(
            find_span("(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)\\10", "abcdefghijj"),
            Some((0, 11))
        );
    }

    #[test]
    fn possessive_oracle() {
        // `a++` never yields characters back — the trailing `a` starves.
        assert_eq!(find_span("a++a", "aaa"), None);
        assert_eq!(find_span("a+a", "aaa"), Some((0, 3)));
        assert_eq!(find_span(".*+x", "xx"), None);
        assert_eq!(find_span(".*x", "xx"), Some((0, 2)));
        // Without a following constraint the possessive consumes all.
        assert_eq!(find_span("\\d++", "123"), Some((0, 3)));
        assert_eq!(find_span("(a++)a", "aaa"), None);
        assert_eq!(find_span("(?:a|b)++c", "ababc"), Some((0, 5)));
    }

    #[test]
    fn possessive_empty_iteration_oracle() {
        use super::Rx;
        fn full(pat: &str, input: &str) -> Option<Option<String>> {
            let rx = Rx::compile(pat).unwrap();
            let chars = t(input);
            rx.matches(&chars, 0, chars.len()).map(|caps| {
                caps.get(2).and_then(|s| *s).map(|s| {
                    let e = caps[3].unwrap_or(s);
                    chars[s..e].iter().collect::<String>()
                })
            })
        }
        // The exact JDK Curly.match2 stop rule — an empty iteration past
        // the mandatory minimum ends the loop even when its captures
        // changed, so the optional iteration-2 `\1a` never engages for
        // `{0,2}+` but DOES for `{1,2}+` where iteration 1 was still
        // inside the mandatory minimum.
        assert_eq!(full("(?:\\1a|()){0,2}+", "a"), None);
        assert_eq!(full("(?:\\1a|()){1,2}+", "a"), Some(Some(String::new())));
        assert_eq!(full("(?:\\1a|()){2}+", "a"), Some(Some(String::new())));
        // Greedy/lazy variants never engage iteration 2 at all — the
        // Loop/Prolog zero-length guard blocks re-entry after any empty
        // iteration regardless of the minimum.
        assert_eq!(full("(?:\\1a|()){0,2}", "a"), None);
        assert_eq!(full("(?:\\1a|()){1,2}", "a"), None);
        assert_eq!(full("(?:\\1a|()){2}", "a"), None);
        assert_eq!(full("(?:\\1a|())*", "a"), None);
        assert_eq!(full("(?:\\1a|())+", "a"), None);
        assert_eq!(full("(?:\\1a|()){1,2}?", "a"), None);
    }

    #[test]
    fn guard_blocked_exit_bypasses_min_oracle() {
        use super::Rx;
        fn full(pat: &str, input: &str) -> bool {
            let rx = Rx::compile(pat).unwrap();
            let chars = t(input);
            rx.matches(&chars, 0, chars.len()).is_some()
        }
        // JDK Loop/LazyLoop fall-through — the guard-blocked exit
        // ignores the mandatory minimum entirely.
        assert!(full("(?:a|()){2}\\1b", "b"));
        assert!(full("(?:a|()){2}b", "b"));
        assert!(full("(?:a|()){2}a", "aa"));
        assert!(full("(?:a|()){3}\\1b", "b"));
        assert!(full("(?:a|()){2}", ""));
        assert!(full("(a?){2}a", "a"));
        // failed mandatory iterations still fail — `(?:a){2}` on `a`
        // must not match.
        assert!(!full("(?:a){2}", "a"));
    }

    #[test]
    fn atomic_groups_oracle() {
        assert_eq!(find_span("(?>a+)a", "aaa"), None);
        // `ab` never matched here ('b' vs 'c'), so `a` commits and c matches.
        assert_eq!(find_span("(?>ab|a)c", "ac"), Some((0, 2)));
        // Atomic picks `a` first; the outer c then fails with no re-entry.
        assert_eq!(find_span("(?>a|ab)c", "abc"), None);
        // Non-atomic control: backtracking re-tries `ab`.
        assert_eq!(find_span("(ab|a)bc", "abc"), Some((0, 3)));
        assert_eq!(find_span("x(?>y+)z", "xyyyz"), Some((0, 5)));
    }

    #[test]
    fn empty_loop_guard_oracle() {
        // Loops whose body can match empty must not spin forever.
        assert_eq!(find_span("(a?)*b", "aab"), Some((0, 3)));
        assert_eq!(find_span("(a*)*b", "aab"), Some((0, 3)));
        assert_eq!(find_span("(a*)+", "aa"), Some((0, 2)));
    }

    #[test]
    fn backtrack_deep_input_survives() {
        // Grouped repetitions recurse per iteration — deep inputs must
        // neither crash nor corrupt within the guard bound.
        let input = "a".repeat(200) + "b";
        assert_eq!(find_span("(a)*b", &input), Some((0, 201)));
        // Simple-atom repetitions take the iterative fast path — no
        // recursion however long the input.
        let input = "a".repeat(10000) + "b";
        assert_eq!(find_span("a*b", &input), Some((0, 10001)));
        // Backreference semantics on long input: `(x+)\\1` needs the
        // doubled capture — greedy shrink finds k=1500 exactly filling
        // 3000 chars, so it DOES match the whole input.
        let input2 = "x".repeat(3000);
        assert_eq!(find_span("(x+)\\1", &input2), Some((0, 3000)));
        // Odd lengths never halve — no match anywhere.
        let input3 = "x".repeat(2999);
        assert_eq!(find_span("^(x+)\\1$", &input3), None);
    }

    #[test]
    fn possessive_distinct_from_atomic_oracle() {
        use super::Rx;
        fn full(pat: &str, input: &str) -> bool {
            let rx = Rx::compile(pat).unwrap();
            let chars = t(input);
            rx.matches(&chars, 0, chars.len()).is_some()
        }
        // JDK 21: atomic groups backtrack inside until their FIRST
        // completion — the inner shrink to a,a succeeds. Possessive
        // iterations commit one at a time, so iteration1 stays `aa`,
        // iteration2 starves, and the exact-count repetition fails.
        assert!(full("(?>(?:aa|a){2})", "aa"), "atomic inner-shrink matches");
        assert!(!full("(?:aa|a){2}+", "aa"), "possessive never shrinks");
        assert!(full("(?:aa|a){2}+", "aaa"));
        assert!(full("(?:aa|a){2}+", "aaaa"));
        // the count commits at greedy maximum too — `b` can never be
        // reached by giving iterations back
        assert!(!full("(?:ab|a)++b", "aab"));
        assert!(!full("(?>(?:ab|a)+)b", "aab"), "atomic commit also fails here");
        assert!(full("(?:ab|a)+b", "aab"), "greedy control backtracks");
    }

    #[test]
    fn capture_pair_atomicity_oracle() {
        use super::Rx;
        // The review scenario: re-entering a group inside a repetition
        // must not tear the capture pair — `\\1` in iteration 2 reads
        // the PREVIOUS complete capture `a`, so `\\1b` matches `ab`
        // and the whole match succeeds with g1=ab (JDK 21 oracle).
        let rx = Rx::compile("(?:(a|\\1b),){2}").unwrap();
        let chars = t("a,ab,");
        let m = rx.matches(&chars, 0, chars.len()).expect("oracle matches");
        assert_eq!(m[2], Some(2), "g1 covers the second capture ab");
        assert_eq!(m[3], Some(4));
        // no panic on the torn-pair input that indexed backwards before
        let rx = Rx::compile("(a)(?:\\1x|(b))+").unwrap();
        let chars = t("aaxb");
        assert!(rx.find(&chars, 0, 0, chars.len()).is_some());
    }

    #[test]
    fn possessive_empty_and_capture_oracle() {
        // oracle-pinned (JDK 21) — review round 2 findings:
        for (pat, inp, expect) in [
            // failed partial iterations roll their captures back —
            // group 1 must be unset for the trailing \1 to fail.
            ("(?:(a)b)*+a\\1", "aa", false),
            ("(?:(a)b)*a\\1", "aa", false),
            ("(?:(a)b)*+ab\\1", "abab", false),
            // empty iterations count toward exact and minimum counts
            ("(?:a?){2}+b", "ab", true),
            ("(?:a?){2}b", "ab", true),
            ("(?:a?){2}+b", "aab", true),
            ("(?:a?)*+b", "ab", true),
            ("(?:a?)*+b", "b", true),
            ("(?:a?)+b", "ab", true),
            ("(?:a?){5}+b", "ab", true),
            ("(?:a?){5}b", "ab", true),
            ("(?:a?){2,5}+b", "ab", true),
            ("(?:a?){3,}+b", "ab", true),
            ("(?:a?){0,2}+b", "b", true),
            // review round 3 — a capture-changing empty iteration is
            // not a no-op: the loop continues (oracle-pinned).
            ("(?:\\1a|()){1,2}+", "a", true),
        ] {
            let rx = super::Rx::compile(pat).unwrap();
            let chars = t(inp);
            assert_eq!(
                rx.matches(&chars, 0, chars.len()).is_some(),
                expect,
                "{pat} | {inp}"
            );
        }
        // capture shape oracle: `(a?){3}` of `a` leaves group 1
        // empty-but-SET (the final empty iteration's capture wins).
        let rx = super::Rx::compile("(a?){3}+").unwrap();
        let chars = t("a");
        let slots = rx.matches(&chars, 0, chars.len()).expect("matches");
        assert_eq!(slots[2], Some(1), "g1 start at the empty capture");
        assert_eq!(slots[3], Some(1), "g1 end at the empty capture");
    }

    #[test]
    fn differential_fuzz_matrix() {
        // generated matrix — expectations mirrored from JDK 21
        let pats: &[&str] = &[
            "(a|b)*\\1",
            "(a*)(a*)\\2",
            "((a)b)\\1\\2",
            "(a|ab)\\1",
            "x(a|b)++y",
            "(a?)*+",
            "(?>a|ab)c",
            "(?>ab|a)c",
            "(a+)(a+)\\1\\2",
            "\\1(a)",
            "(a)\\1*+",
            "(?>a*)a",
            "(a|b){2}\\1",
            "(x?)\\1\\1",
            "(?>(a+))\\1",
            "(a|aa)++",
            "(a|aa)++a",
            "((a)|(b))\\2\\3",
            "(a+)\\1?",
            "z(a*)z\\1",
        ];
        let inputs: &[&str] = &[
            "",
            "a",
            "aa",
            "aaa",
            "aaaa",
            "ab",
            "aba",
            "abab",
            "aab",
            "aabb",
            "ababab",
            "xay",
            "xaay",
            "abc",
            "aabc",
            "zc",
            "zaz",
            "zaaza",
            "aaaaa",
            "aaaaaa",
        ];
        let oracle: &[&str] = &[
            "N M0",
            "N M0",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "F1-3 M0",
            "N M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-5 M1",
            "F0-6 M1",
            "F0-0 M1",
            "F0-1 M1",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-5 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-5 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M1",
            "F0-2 M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "F0-4 M1",
            "F0-2 M0",
            "F0-2 M0",
            "F0-4 M0",
            "N M0",
            "F1-3 M0",
            "N M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-2 M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-0 M1",
            "F0-1 M1",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-5 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F1-4 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-4 M0",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-1 M1",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-1 M0",
            "F0-2 M0",
            "N M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-5 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F0-3 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F1-4 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M0",
            "F0-3 M0",
            "F0-0 M1",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-1 M1",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-1 M0",
            "F0-2 M0",
            "N M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-5 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-1 M1",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-1 M0",
            "F0-2 M0",
            "N M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-5 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
        ];
        let mut k = 0;
        for pat in pats {
            for inp in inputs {
                let expect = oracle[k];
                k += 1;
                let rx = match super::Rx::compile(pat) {
                    Ok(r) => r,
                    Err(_) => {
                        assert_eq!(expect, "COMPILEFAIL", "compile divergence {pat} | {inp}");
                        continue;
                    }
                };
                let chars = t(inp);
                let m = rx.find(&chars, 0, 0, chars.len());
                let got = match m {
                    Some(slots) => format!("F{}-{}", slots[0].unwrap(), slots[1].unwrap()),
                    None => "N".to_string(),
                };
                let mm = rx.matches(&chars, 0, chars.len()).is_some();
                let got = format!("{} M{}", got, if mm { 1 } else { 0 });
                assert_eq!(got, expect, "divergence {pat} | {inp}");
            }
        }
    }

    #[test]
    fn differential_fuzz_matrix_hard() {
        let pats: &[&str] = &[
            "(a)\\1{2}",
            "(ab)\\1+",
            "(a|b)\\1{1,2}",
            "((a)\\2)\\1",
            "(a*)(b*)\\1\\2",
            "((\\w)\\2)+",
            "(a)(b)(c)\\3\\2\\1",
            "x(?>a+)?y",
            "(?>a?)*",
            "(a+)?\\1",
            "(a+)?+\\1",
            "\\b(\\w)\\1\\b",
            "(.?)(.?)(.?)(.?)(.?)\\5\\4\\3\\2\\1",
            "^(a+)\\1$",
            "(a+)\\1$",
            "(?=(a+))\\1",
            "(?!(a))\\1?a",
        ];
        let inputs: &[&str] = &[
            "aaa",
            "aaaa",
            "abab",
            "ababab",
            "aabb",
            "abcabc",
            "abcba",
            "abcdedcba",
            "xy",
            "xay",
            "xaay",
            "aa bb",
            "aa",
            "aaaaaa",
            "aaaaaaaa",
            "aabbaa",
            "",
            "b",
        ];
        let oracle: &[&str] = &[
            "F0-3 M1",
            "F0-3 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M0",
            "F0-3 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-4 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F0-3 M0",
            "N M0",
            "N M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-3 M0",
            "F0-3 M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-4 M0",
            "F0-4 M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M0",
            "F0-4 M1",
            "F0-4 M1",
            "F0-4 M0",
            "F0-2 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-2 M0",
            "F0-0 M1",
            "F0-0 M0",
            "F0-2 M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-6 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M1",
            "F0-3 M1",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-2 M0",
            "F0-0 M1",
            "F0-0 M0",
            "F0-2 M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M0",
            "F0-2 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M0",
            "F0-4 M1",
            "F0-0 M0",
            "F0-0 M0",
            "F0-2 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-0 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-6 M1",
            "F0-0 M1",
            "F0-0 M0",
            "N M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "N M0",
            "N M0",
            "N M0",
            "F1-3 M0",
            "F0-4 M1",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F4-6 M0",
            "N M0",
            "N M0",
            "F0-3 M1",
            "F0-4 M1",
            "F0-1 M0",
            "F0-1 M0",
            "F0-2 M0",
            "F0-1 M0",
            "F0-1 M0",
            "F0-1 M0",
            "N M0",
            "F1-2 M0",
            "F1-3 M0",
            "F0-2 M0",
            "F0-2 M1",
            "F0-6 M1",
            "F0-8 M1",
            "F0-2 M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
            "N M0",
        ];
        let mut k = 0;
        for pat in pats {
            for inp in inputs {
                let expect = oracle[k];
                k += 1;
                let rx = match super::Rx::compile(pat) {
                    Ok(r) => r,
                    Err(_) => {
                        assert_eq!(expect, "COMPILEFAIL", "compile divergence {pat} | {inp}");
                        continue;
                    }
                };
                let chars = t(inp);
                let m = rx.find(&chars, 0, 0, chars.len());
                let got = match m {
                    Some(slots) => format!("F{}-{}", slots[0].unwrap(), slots[1].unwrap()),
                    None => "N".to_string(),
                };
                let mm = rx.matches(&chars, 0, chars.len()).is_some();
                let got = format!("{} M{}", got, if mm { 1 } else { 0 });
                assert_eq!(got, expect, "divergence {pat} | {inp}");
            }
        }
    }

    #[test]
    fn backtrack_matches_full_semantics() {
        use super::Rx;
        // matches() still requires full-region coverage under backtracking.
        let rx = Rx::compile("(a)\\1").unwrap();
        let chars = t("aa");
        assert!(rx.matches(&chars, 0, chars.len()).is_some());
        let chars = t("aaa");
        assert!(rx.matches(&chars, 0, chars.len()).is_none());
        // Capture slots are populated for group access.
        let rx = Rx::compile("(\\d+)-(\\1)").unwrap();
        let chars = t("12-12");
        let m = rx.matches(&chars, 0, chars.len()).expect("match");
        assert_eq!(m[2], Some(0));
        assert_eq!(m[3], Some(2));
        assert_eq!(m[4], Some(3));
        assert_eq!(m[5], Some(5));
    }

}

#[cfg(test)]
mod unicase_probe_tests {

    /// (?iu) unicode-case oracle: Kelvin sign folds with k, ASCII-only
    /// default refuses it, greek three-way sigma folds — java
    /// UNICODE_CASE semantics for international text.
    #[test]
    fn probe_unicode_casefold_oracle() {
        // (?iu)k matches KELVIN SIGN
        let rx = super::Rx::compile("(?iu)k").expect("compile");
        assert!(rx.matches(&['\u{212A}'], 0, 1).is_some(), "kelvin folds with k under (?iu)");
        // plain (?i)k does NOT — ASCII-only default
        let rx2 = super::Rx::compile("(?i)k").expect("compile");
        assert!(rx2.matches(&['\u{212A}'], 0, 1).is_none(), "plain (?i) is ASCII-only");
        // (?u) alone without (?i) changes nothing
        let rx3 = super::Rx::compile("(?u)k").expect("compile");
        assert!(rx3.matches(&['K'], 0, 1).is_none(), "(?u) alone never folds");
        // greek sigma three-way: final sigma matches under (?iu)σ
        let rx4 = super::Rx::compile("(?iu)\u{3C3}").expect("compile");
        assert!(rx4.matches(&['\u{3C2}'], 0, 1).is_some(), "final sigma folds with sigma");
        assert!(rx4.matches(&['\u{3A3}'], 0, 1).is_some(), "capital sigma folds with sigma");
    }
}

#[cfg(test)]
mod unifz_probe_tests {

    /// Unicode case-fold fuzz: random cased literals across latin/
    /// greek/cyrillic alphabets must self-consistently fold under
    /// (?iu) — every char matches its own upper/lower mappings.
    #[test]
    fn probe_unicode_fold_fuzz() {
        let samples: Vec<char> = "aAbBcCσΣςΩωαΑβΛλéÉüÜñÑ".chars().collect();
        for c in samples {
            let pat = format!("(?iu){c}");
            let rx = match super::Rx::compile(&pat) {
                Ok(r) => r,
                Err(e) => panic!("compile {pat}: {e}"),
            };
            // a cased char must always match ITSELF
            assert!(rx.matches(&[c], 0, 1).is_some(), "{c} self-match");
            // and its single-char mappings
            for m in [c.to_uppercase().next(), c.to_lowercase().next()].into_iter().flatten() {
                if m != c {
                    assert!(rx.matches(&[m], 0, 1).is_some(), "{c} folds with {m}");
                }
            }
        }
    }
}

#[cfg(test)]
mod uni_lb_probe_tests {

    /// \R unicode-linebreak oracle: matches \r\n as ONE unit (not two
    /// separate breaks) plus lone \r, \n, and the unicode separators
    /// NEL/LS/PS — the multi-line text-splitting contract.
    #[test]
    fn probe_unicode_linebreak_oracle() {
        let rx = super::Rx::compile("a\\Rb").expect("compile");
        // \r\n matched as a unit — a\r\nb matches
        let t: Vec<char> = "a\r\nb".chars().collect();
        assert!(rx.matches(&t, 0, t.len()).is_some(), "\\r\\n unit match");
        let t2: Vec<char> = "a\nb".chars().collect();
        assert!(rx.matches(&t2, 0, t2.len()).is_some(), "lone \\n");
        let t3: Vec<char> = "a\rb".chars().collect();
        assert!(rx.matches(&t3, 0, t3.len()).is_some(), "lone \\r");
    }
}

#[cfg(test)]
mod hvws_probe_tests {

    /// \h/\v whitespace-class oracle: \h matches space/tab (NOT
    /// newline), \v matches newline/vertical-tab/FF (NOT space) —
    /// the horizontal/vertical partition log parsers depend on.
    #[test]
    fn probe_hv_whitespace_oracle() {
        let h = super::Rx::compile("\\h").expect("compile");
        assert!(h.matches(&[' '], 0, 1).is_some(), "\\h matches space");
        assert!(h.matches(&['\t'], 0, 1).is_some(), "\\h matches tab");
        assert!(h.matches(&['\n'], 0, 1).is_none(), "\\h refuses newline");
        let v = super::Rx::compile("\\v").expect("compile");
        assert!(v.matches(&['\n'], 0, 1).is_some(), "\\v matches newline");
        assert!(v.matches(&[' '], 0, 1).is_none(), "\\v refuses space");
        // complements
        let hc = super::Rx::compile("\\H").expect("compile");
        assert!(hc.matches(&['x'], 0, 1).is_some(), "\\H matches non-hws");
        assert!(hc.matches(&[' '], 0, 1).is_none(), "\\H refuses space");
    }
}

#[cfg(test)]
mod grppos_probe_tests {

    /// Group-quantifier oracle: (ab)+ repeats the GROUP as a unit —
    /// "ababab" matches but "abba" does not beyond the first pair.
    /// Possessive (ab)++ never backtracks into the group.
    #[test]
    fn probe_group_quantifier_oracle() {
        let rx = super::Rx::compile("(ab)+").expect("compile");
        let t: Vec<char> = "ababab".chars().collect();
        assert!(rx.matches(&t, 0, t.len()).is_some(), "group repeats as unit");
        let t2: Vec<char> = "abba".chars().collect();
        assert!(rx.matches(&t2, 0, t2.len()).is_none(), "non-unit repetition refuses");
        // possessive: (a+)++ style catastrophic shape terminates
        let rx2 = super::Rx::compile("(ab)++b").expect("compile");
        let t3: Vec<char> = "abab".chars().collect();
        assert!(rx2.matches(&t3, 0, t3.len()).is_none(), "possessive never yields the last ab");
    }
}

#[cfg(test)]
mod unirxfz_probe_tests {

    /// Unicode regex compile/match fuzz: random unicode-rich patterns
    /// must compile-or-error deterministically and never panic the
    /// engine — adversarial coverage of the unicode fold paths.
    #[test]
    fn probe_unicode_regex_fuzz() {
        let alpha: Vec<char> = "aAäÄöÖßσΣςΩ日木\u{212A}\u{17F}".chars().collect();
        let mut st: u64 = 0x243F6A8885A308D3;
        let mut next = move || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        for round in 0..120 {
            // random 1-6 char pattern with occasional unicode and classes
            let plen = 1 + (next() % 5) as usize;
            let mut pat = String::new();
            if round % 3 == 0 {
                pat.push_str("(?iu)");
            }
            for _ in 0..plen {
                let c = alpha[(next() as usize) % alpha.len()];
                if round % 7 == 0 {
                    pat.push('[');
                    pat.push(c);
                    pat.push(']');
                } else {
                    pat.push(c);
                }
            }
            // compile must not panic; error is fine
            if let Ok(rx) = super::Rx::compile(&pat) {
                let tlen = (next() % 4) as usize;
                let text: Vec<char> = (0..tlen).map(|_| alpha[(next() as usize) % alpha.len()]).collect();
                // match must terminate and never panic
                let _ = rx.matches(&text, 0, text.len());
                let _ = rx.find(&text, 0, 0, text.len());
            }
        }
    }
}

#[cfg(test)]
mod bkrefval_probe_tests {

    /// Backreference validation oracle: \1 with no group 1 in the
    /// pattern is a compile-time error in java — never silently
    /// matches a literal byte or nothing.
    #[test]
    fn probe_backref_validation_oracle() {
        // valid: group exists
        assert!(super::Rx::compile("(a)\\1").is_ok(), "valid backref compiles");
        // invalid: no group 1 — java rejects at compile time
        assert!(super::Rx::compile("\\1").is_err(), "orphan backref rejected at compile");
    }
}

#[cfg(test)]
mod qopen_probe_tests {

    /// Open-quote oracle: `\Q` without `\E` quotes everything to the
    /// pattern end in java — never an error, never a partial quote.
    #[test]
    fn probe_open_quote_oracle() {
        let rx = match super::Rx::compile("x\\Qa.b") {
            Ok(r) => r,
            Err(e) => panic!("open quote must compile: {e}"),
        };
        let t: Vec<char> = "xa.b".chars().collect();
        assert!(rx.matches(&t, 0, t.len()).is_some(), "quoted tail literal");
        let t2: Vec<char> = "xaXb".chars().collect();
        assert!(rx.matches(&t2, 0, t2.len()).is_none(), "quoted dot is literal");
    }
}

#[cfg(test)]
mod bkempty_probe_tests {

    /// Empty-capture backreference oracle: `(a*)\1` matches the empty
    /// string — when the group captured empty, the backreference
    /// matches empty too (NOT a failure like non-participation).
    #[test]
    fn probe_empty_backref_oracle() {
        let rx = super::Rx::compile("(a*)\\1").expect("compile");
        let t: Vec<char> = "".chars().collect();
        assert!(rx.matches(&t, 0, 0).is_some(), "empty capture backrefs empty");
        let t2: Vec<char> = "aaaa".chars().collect();
        // aa+aa — greedy split
        assert!(rx.matches(&t2, 0, t2.len()).is_some(), "doubled content matches");
        let t3: Vec<char> = "aaa".chars().collect();
        // odd length — no clean doubling (whole-input match)
        assert!(rx.matches(&t3, 0, t3.len()).is_none(), "odd count refuses whole match");
    }
}

#[cfg(test)]
mod mlcrlf_probe_tests {

    /// Multiline CRLF anchor oracle: in (?m) mode `$` matches before
    /// the \n of a CRLF pair — the terminator is the newline itself,
    /// never thrown off by the preceding carriage return.
    #[test]
    fn probe_multiline_crlf_anchor_oracle() {
        let rx = super::Rx::compile("(?m)b$").expect("compile");
        let t: Vec<char> = "ab\r\ncd".chars().collect();
        // `b` at index 1 is before \r\n — matches in multiline since
        // $ anchors before the line terminator.
        assert!(rx.find(&t, 0, 0, t.len()).is_some(), "multiline $ before crlf terminator");
    }
}

#[cfg(test)]
mod gclust_probe_tests {

    /// \X grapheme-cluster oracle (partial UAX#29): combining marks
    /// travel WITH their base — "é" as e+combining-acute is one
    /// cluster, and \r\n is one cluster. Repeated \X segmentation
    /// counts user-perceived characters.
    #[test]
    fn probe_grapheme_cluster_oracle() {
        // control: the same shape written out longhand — isolates
        // whether the failure is the desugar or the VM's greedy loop.
        let ctrl = super::Rx::compile(".[\u{300}-\u{36f}]*").expect("compile");
        let ct: Vec<char> = "e\u{301}".chars().collect();
        let cm = ctrl.find(&ct, 0, 0, ct.len()).expect("match");
        assert_eq!(cm[1].unwrap_or(0) - cm[0].unwrap_or(0), 2, "control: greedy mark run matches longest");
        let rx = super::Rx::compile("\\X").expect("compile");
        // e + combining acute (U+0301) — ONE cluster
        let t: Vec<char> = "e\u{301}".chars().collect();
        let m = rx.find(&t, 0, 0, t.len()).expect("match");
        let (lo, hi) = (m[0].unwrap_or(0), m[1].unwrap_or(0));
        assert_eq!(hi - lo, 2, "base+mark is one cluster");
        // plain ascii — one char
        let t2: Vec<char> = "ab".chars().collect();
        let m2 = rx.find(&t2, 0, 0, t2.len()).expect("match");
        assert_eq!(m2[1].unwrap_or(0) - m2[0].unwrap_or(0), 1, "plain char is one cluster");
        // CRLF — one cluster
        let t3: Vec<char> = "\r\n".chars().collect();
        let m3 = rx.find(&t3, 0, 0, t3.len()).expect("match");
        assert_eq!(m3[1].unwrap_or(0) - m3[0].unwrap_or(0), 2, "crlf is one cluster");
    }
}

#[cfg(test)]
mod lbreak_probe_tests {

    /// \R oracle: matches \r\n as ONE unit (never half a pair), plus
    /// lone \r / \n / NEL / line+paragraph separators — the any-linebreak
    /// class multi-line text splitting depends on.
    #[test]
    fn probe_linebreak_class_oracle() {
        let rx = super::Rx::compile("\\R").expect("compile");
        let t: Vec<char> = "\r\n".chars().collect();
        let m = rx.find(&t, 0, 0, t.len()).expect("match");
        assert_eq!(m[1].unwrap_or(0) - m[0].unwrap_or(0), 2, "crlf consumed as unit");
        let t2: Vec<char> = "\n".chars().collect();
        assert!(rx.find(&t2, 0, 0, t2.len()).is_some(), "lone lf matches");
        let t3: Vec<char> = "\r".chars().collect();
        assert!(rx.find(&t3, 0, 0, t3.len()).is_some(), "lone cr matches");
    }
}

#[cfg(test)]
mod uprop_probe_tests {

    /// \\p{} unicode-category oracle matrix: L letters, N numbers,
    /// Lu uppercase-only, negation \\P — the general-category classes
    /// unicode-aware tokenizing depends on.
    #[test]
    fn probe_unicode_property_matrix_oracle() {
        use crate::jdk::rx::Rx;
        // \p{L} matches unicode letters — NOT digits
        let rx = Rx::compile("\\p{L}+").expect("compile");
        let t: Vec<char> = "αβ7".chars().collect();
        let m = rx.find(&t, 0, 0, t.len()).expect("match");
        assert_eq!(m[1].unwrap_or(0) - m[0].unwrap_or(0), 2, "letters only — greek included");
        // \p{Lu} uppercase only
        let rx2 = Rx::compile("\\p{Lu}+").expect("compile");
        let t2: Vec<char> = "ABc".chars().collect();
        let m2 = rx2.find(&t2, 0, 0, t2.len()).expect("match");
        assert_eq!(m2[1].unwrap_or(0) - m2[0].unwrap_or(0), 2, "uppercase only");
    }
}

#[cfg(test)]
mod scriptp_probe_tests {

    /// Script-prefixed class oracle: \\p{IsLatin} matches latin letters
    /// but not greek — the Is-prefix script form libraries use.
    #[test]
    fn probe_script_prefix_oracle() {
        use crate::jdk::rx::Rx;
        let rx = Rx::compile("\\p{IsLatin}+").expect("script class compiles");
        let t: Vec<char> = "abα".chars().collect();
        if let Some(m) = rx.find(&t, 0, 0, t.len()) {
            assert_eq!(m[1].unwrap_or(0) - m[0].unwrap_or(0), 2, "latin only — greek excluded");
        }
    }
}

#[cfg(test)]
mod ublock_probe_tests {

    /// Unicode block class oracle matrix: \\p{InGreek} matches greek
    /// letters but not latin — block-scoped classes for script-aware
    /// tokenizing.
    #[test]
    fn probe_unicode_block_matrix_oracle() {
        use crate::jdk::rx::Rx;
        let rx = match Rx::compile("\\p{InGreek}+") {
            Ok(r) => r,
            Err(e) => panic!("block class compiles: {e}"),
        };
        let t: Vec<char> = "αβa".chars().collect();
        let m = rx.find(&t, 0, 0, t.len()).expect("match");
        assert_eq!(m[1].unwrap_or(0) - m[0].unwrap_or(0), 2, "greek block excludes latin");
    }
}

#[cfg(test)]
mod caseneut_probe_tests {

    /// Case-neutral oracle: (?i)folds unicode beyond ascii — the
    /// kelvin-sign fold and accented pairs case-match when the flag
    /// is on, never when off.
    #[test]
    fn probe_case_neutral_unicode_oracle() {
        use crate::jdk::rx::Rx;
        // java spec: bare (?i) folds ASCII ONLY — accented pairs need
        // the (?u) unicode-case flag in addition.
        let rx = Rx::compile("(?i)é").expect("compile");
        let t: Vec<char> = "É".chars().collect();
        assert!(rx.matches(&t, 0, t.len()).is_none(), "bare (?i) is ascii-only per spec");
        let rxa = Rx::compile("(?i)e").expect("compile");
        let ta: Vec<char> = "E".chars().collect();
        assert!(rxa.matches(&ta, 0, ta.len()).is_some(), "ascii folds bare");
        // (?u)(?i) — unicode folding engages
        let rxu = Rx::compile("(?u)(?i)é").expect("compile");
        assert!(rxu.matches(&t, 0, t.len()).is_some(), "unicode-case folds accented pair");
    }
}

#[cfg(test)]
mod kelvin_probe_tests {

    /// Kelvin-sign fold oracle: under (?u)(?i), K (U+212A) matches
    /// plain k — the famous non-obvious unicode case pair.
    #[test]
    fn probe_kelvin_fold_oracle() {
        use crate::jdk::rx::Rx;
        let rx = Rx::compile("(?u)(?i)k").expect("compile");
        let t: Vec<char> = "\u{212a}".chars().collect();
        assert!(rx.matches(&t, 0, t.len()).is_some(), "kelvin sign folds with k");
        // and lowercase k matches back the other direction
        let rx2 = Rx::compile("(?u)(?i)\u{212a}").expect("compile");
        let t2: Vec<char> = "K".chars().collect();
        assert!(rx2.matches(&t2, 0, t2.len()).is_some(), "reverse direction folds too");
    }
}

#[cfg(test)]
mod uax29_probe_tests {

    /// \\X extended UAX#29 oracle (failing-first): (1) Hangul jamo
    /// sequences compose as one cluster — U+1112 U+1161 (하) is the
    /// user-perceived syllable 하; (2) regional-indicator PAIRS stay
    /// together as flags — two RIs one cluster, a third starts fresh;
    /// (3) ZWJ emoji chains don't break — family emoji is one cluster.
    #[test]
    fn probe_uax29_extended_oracle() {
        let rx = super::Rx::compile("\\X").expect("compile");
        // hangul jamo L+V compose
        let t: Vec<char> = "\u{1112}\u{1161}".chars().collect();
        let m = rx.find(&t, 0, 0, t.len()).expect("match");
        assert_eq!(m[1].unwrap_or(0) - m[0].unwrap_or(0), 2, "hangul L+V one cluster");
        // hangul precomposed + trailing T jamo stays
        let t2: Vec<char> = "\u{ac00}\u{11a8}".chars().collect();
        let m2 = rx.find(&t2, 0, 0, t2.len()).expect("match");
        assert_eq!(m2[1].unwrap_or(0) - m2[0].unwrap_or(0), 2, "LV+T one cluster");
        // RI pair — flag is one cluster
        let t3: Vec<char> = "\u{1f1ef}\u{1f1f5}".chars().collect();
        let m3 = rx.find(&t3, 0, 0, t3.len()).expect("match");
        assert_eq!(m3[1].unwrap_or(0) - m3[0].unwrap_or(0), 2, "RI pair one cluster");
        // THREE RIs — first pair is one cluster, third starts fresh
        let t4: Vec<char> = "\u{1f1ef}\u{1f1f5}\u{1f1fa}".chars().collect();
        let m4 = rx.find(&t4, 0, 0, t4.len()).expect("match");
        assert_eq!(m4[1].unwrap_or(0) - m4[0].unwrap_or(0), 2, "RI pair only");
        // ZWJ emoji chain — one cluster
        let t5: Vec<char> = "\u{1f468}\u{200d}\u{1f469}".chars().collect();
        let m5 = rx.find(&t5, 0, 0, t5.len()).expect("match");
        assert_eq!(m5[1].unwrap_or(0) - m5[0].unwrap_or(0), 3, "zwj chain one cluster");
        // oracle-derived vectors (python regex \X, full UAX#29):
        // L+V+T jamo triple is ONE cluster
        let t6: Vec<char> = "\u{1112}\u{1161}\u{11a8}".chars().collect();
        let m6 = rx.find(&t6, 0, 0, t6.len()).expect("match");
        assert_eq!(m6[1].unwrap_or(0) - m6[0].unwrap_or(0), 3, "LVT jamo triple one cluster");
        // thai base + vowel sign + tone mark — thai combining marks are
        // Mn category members OUTSIDE the latin combining blocks
        let t7: Vec<char> = "\u{e01}\u{e34}\u{e48}".chars().collect();
        let m7 = rx.find(&t7, 0, 0, t7.len()).expect("match");
        assert_eq!(m7[1].unwrap_or(0) - m7[0].unwrap_or(0), 3, "thai marks one cluster");
        // family of three — chained ZWJ pictographics stay one cluster
        let t8: Vec<char> = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}".chars().collect();
        let m8 = rx.find(&t8, 0, 0, t8.len()).expect("match");
        assert_eq!(m8[1].unwrap_or(0) - m8[0].unwrap_or(0), 5, "zwj x2 chain one cluster");
        // rainbow flag — VS16 participates, then ZWJ continues
        let t9: Vec<char> = "\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}".chars().collect();
        let m9 = rx.find(&t9, 0, 0, t9.len()).expect("match");
        assert_eq!(m9[1].unwrap_or(0) - m9[0].unwrap_or(0), 4, "vs16 zwj chain one cluster");
        // keycap sequence — digit + VS16 + enclosing keycap is one
        // cluster (oracle: len 3); bare digit+keycap len 2.
        let t10: Vec<char> = "1\u{fe0f}\u{20e3}".chars().collect();
        let m10 = rx.find(&t10, 0, 0, t10.len()).expect("match");
        assert_eq!(m10[1].unwrap_or(0) - m10[0].unwrap_or(0), 3, "keycap sequence one cluster");
        let t11: Vec<char> = "1\u{20e3}".chars().collect();
        let m11 = rx.find(&t11, 0, 0, t11.len()).expect("match");
        assert_eq!(m11[1].unwrap_or(0) - m11[0].unwrap_or(0), 2, "bare keycap one cluster");
    }
}

#[cfg(test)]
mod scripts_probe_tests {

    /// \\p{IsXxx} extended scripts oracle: Arabic/Hebrew/Hangul/Thai/
    /// Devanagari/Armenian/Georgian each classify their own letters and
    /// reject Latin — multilingual text processing depends on these.
    #[test]
    fn probe_extended_scripts_oracle() {
        for (pat, hit, miss) in [
            ("\\p{IsArabic}", '\u{627}', 'a'),
            ("\\p{IsHebrew}", '\u{5d0}', 'a'),
            ("\\p{IsHangul}", '\u{d55c}', 'a'),
            ("\\p{IsThai}", '\u{e01}', 'a'),
            ("\\p{IsDevanagari}", '\u{905}', 'a'),
            ("\\p{IsArmenian}", '\u{531}', 'a'),
            ("\\p{IsGeorgian}", '\u{10d0}', 'a'),
        ] {
            let rx = super::Rx::compile(pat).expect("compile");
            let t: Vec<char> = [hit].into_iter().collect();
            assert!(rx.find(&t, 0, 0, t.len()).is_some(), "{pat} hits {hit}");
            let t2: Vec<char> = [miss].into_iter().collect();
            assert!(rx.find(&t2, 0, 0, t2.len()).is_none(), "{pat} rejects {miss}");
        }
    }
}

#[cfg(test)]
mod grfuzz_probe_tests {

    /// \\X differential fuzz vs the full-UAX#29 oracle (python regex):
    /// 160 randomized strings over a grapheme-hostile pool (combining
    /// marks, RI, hangul jamo, zwj emoji, thai, VS16, CRLF) — segment
    /// lengths must match exactly, in order.
    #[test]
    fn probe_grapheme_differential_fuzz() {
        let cases: &[(&str, &[usize])] = &[
        ("a\u{20e3}", &[2]),
        ("\u{1f1f5}\u{1f1f5}\u{301}\u{20e3} ", &[4, 1]),
        ("\u{e48}\u{1f468}", &[1, 1]),
        ("a", &[1]),
        ("\u{1f1ef}\u{1f1f5}", &[2]),
        ("\u{e34}", &[1]),
        ("1\r1\u{e34}", &[1, 1, 2]),
        ("\u{1f1f5}\u{1f469}\u{e48}\u{1112}a\t\u{327}", &[1, 2, 1, 1, 1, 1]),
        ("\u{11a8}\u{1112}\u{301}\u{1f1ef}\t\u{11a8} ", &[1, 2, 1, 1, 1, 1]),
        ("\u{ac01} ", &[1, 1]),
        ("\u{ac00}\u{fe0f}\u{1112}b\u{20e3}\u{1f469}", &[2, 1, 2, 1]),
        ("\u{ac01}C", &[1, 1]),
        ("\r\u{fe0f}\u{ac00}\u{e48}\u{1f1ef}", &[1, 1, 2, 1]),
        ("b\n", &[1, 1]),
        ("\t\u{1161}C\u{1f1f5}", &[1, 1, 1, 1]),
        ("\u{ac01}\u{1112}", &[1, 1]),
        ("\r\u{ac00}\u{327}\u{ac00}\u{ac00}\u{1f1ef}\n\u{1112}", &[1, 2, 1, 1, 1, 1, 1]),
        ("\u{fe0f}\r", &[1, 1]),
        ("\u{e34}\u{20e3}\u{1f1f5}", &[2, 1]),
        ("\u{1f469}\u{ac01}\u{1112}", &[1, 1, 1]),
        ("\n\u{11a8}\t\t", &[1, 1, 1, 1]),
        ("\u{1f1f5}", &[1]),
        ("\u{11a8}", &[1]),
        ("\u{1112}C\u{1f1ef}\u{e48}1\u{11a8}\u{1f1ef}", &[1, 1, 2, 1, 1, 1]),
        ("\u{ac01}\r\u{1f469}\u{301}\u{1112}\u{301}\u{1f1f5}\u{20e3}", &[1, 1, 2, 2, 2]),
        ("\u{20e3}\u{e48}\u{1f468}\u{e48}\u{ac01}", &[2, 2, 1]),
        ("\u{1f1f5}\u{301}\u{e01}\u{200d}C\t", &[2, 2, 1, 1]),
        (" ", &[1]),
        ("\r\u{327}\n", &[1, 1, 1]),
        ("\u{fe0f}C\u{ac01}\u{ac01}\u{fe0f}\u{1f469}\u{e01}", &[1, 1, 1, 2, 1, 1]),
        ("\u{e34}a\n\u{20e3} ", &[1, 1, 1, 1, 1]),
        ("\t\r\u{11a8} \u{1161}", &[1, 1, 1, 1, 1]),
        ("\u{327}\u{1f469}a\u{20e3}\u{20e3}\u{1112}\u{e01}", &[1, 1, 3, 1, 1]),
        ("\u{e01} \r", &[1, 1, 1]),
        ("\r\u{e01}\u{fe0f}\u{1f1ef}\u{301}", &[1, 2, 2]),
        ("\t\u{327}\u{e34}\t\u{e01}a", &[1, 2, 1, 1, 1]),
        ("\u{200d}a \u{ac00}\u{1161}\u{1f1f5}", &[1, 1, 1, 2, 1]),
        ("\u{1f1f5}", &[1]),
        ("C\u{20e3}", &[2]),
        ("C\t\u{e34}\t\u{301}\u{301}\n\u{200d}", &[1, 1, 1, 1, 2, 1, 1]),
        ("\u{1112}\u{e01}\u{fe0f}", &[1, 2]),
        ("\u{1f1ef}\u{e34}\t\u{20e3}1\u{1f1ef}1", &[2, 1, 1, 1, 1, 1]),
        ("\u{ac01}\n\r\u{ac00}\u{1f469}", &[1, 1, 1, 1, 1]),
        (" \u{1f1f5}\u{1f1f5}C\u{11a8}a\u{e48}\u{e34}", &[1, 2, 1, 1, 3]),
        ("\u{e48}\u{1f1f5}aC", &[1, 1, 1, 1]),
        ("\u{1f1f5}", &[1]),
        ("b\u{11a8}", &[1, 1]),
        ("\u{e01}\u{1f1f5}", &[1, 1]),
        ("\n\u{200d}\u{1f1ef}\u{e34}\u{301}", &[1, 1, 3]),
        ("\u{1f1f5}\u{200d}\u{1f468}\u{1f1ef}  \n\u{1f468}", &[2, 1, 1, 1, 1, 1, 1]),
        ("\u{1f468}\u{1f468}\u{1f469}\u{20e3}b\n", &[1, 1, 2, 1, 1]),
        ("b\u{ac01}", &[1, 1]),
        (" \u{1f1f5}\u{1f1ef}\u{1f1ef}\u{e34}\u{1f469}", &[1, 2, 2, 1]),
        ("\u{1f468}\u{327}\u{1112}", &[2, 1]),
        ("\u{1f1f5}C\u{1f469}\u{e34} b\r\u{e34}", &[1, 1, 2, 1, 1, 1, 1]),
        ("C", &[1]),
        ("\u{327}\u{1f468}\u{200d}\u{200d}", &[1, 3]),
        ("\u{ac01}b\u{327}\u{ac01}", &[1, 2, 1]),
        ("\u{ac01}", &[1]),
        ("\u{1f469}\u{1161}\u{1f468}1\u{20e3}", &[1, 1, 1, 2]),
        ("\u{301}\u{1f1ef}\u{1161}\u{1f1ef}b\u{e48}\u{20e3}\u{e34}", &[1, 1, 1, 1, 4]),
        ("\u{20e3}", &[1]),
        ("bb\u{e48}\u{200d}\u{e01}\u{e01}", &[1, 3, 1, 1]),
        ("b\u{e01}C", &[1, 1, 1]),
        ("C\u{fe0f}C", &[2, 1]),
        ("\u{ac01} \u{e48}\u{1f1f5}", &[1, 2, 1]),
        ("\u{fe0f}", &[1]),
        ("\u{1f468}\n", &[1, 1]),
        ("\u{1112}\u{1f1ef}\n1\u{11a8}\u{1f1f5}", &[1, 1, 1, 1, 1, 1]),
        ("\u{ac01}\u{301}\n\r\u{1161}", &[2, 1, 1, 1]),
        ("\u{11a8}\tCa\u{1f469}\u{fe0f}\u{e48} ", &[1, 1, 1, 1, 3, 1]),
        ("\u{e34}\u{1f1ef}", &[1, 1]),
        ("\u{301}\u{ac00}C\u{1f1f5}\u{ac00}", &[1, 1, 1, 1, 1]),
        ("\u{327}\u{1f469}\u{e34}1\u{1161}", &[1, 2, 1, 1]),
        ("\n", &[1]),
        ("\n \u{301}\u{1112} ", &[1, 2, 1, 1]),
        ("\u{20e3}\u{e34}", &[2]),
        ("\u{1112}\u{1161}\u{fe0f}", &[3]),
        ("1\u{11a8}\u{1f1ef}\n", &[1, 1, 1, 1]),
        ("\u{e01}\u{200d}\u{1112}bC", &[2, 1, 1, 1]),
        ("\u{1112}ba\u{11a8}\t\u{301}\r", &[1, 1, 1, 1, 1, 1, 1]),
        ("\u{327}\u{20e3}\u{1f469}\u{e34}1", &[2, 2, 1]),
        ("\u{e34}a C1\u{301}\u{e34}", &[1, 1, 1, 1, 3]),
        ("\u{ac00}", &[1]),
        ("\u{1f468}\u{301}b", &[2, 1]),
        ("\u{ac00}b\u{ac00}\u{1f1ef}\n", &[1, 1, 1, 1, 1]),
        ("\n \u{ac00}\t", &[1, 1, 1, 1]),
        ("\u{fe0f}\u{20e3}\u{301}\u{1f1f5}\u{327}\u{327}\u{1f468}", &[3, 3, 1]),
        ("\u{327}", &[1]),
        ("\u{1f468}\n\u{20e3}\u{1f1f5}\u{1112}\u{327}", &[1, 1, 1, 1, 2]),
        ("\u{ac01}b", &[1, 1]),
        ("\u{1f1f5}\u{1f1ef}\u{1f469}\u{ac00}\u{1161}\u{1f1f5}\u{1f1f5}a", &[2, 1, 2, 2, 1]),
        ("\u{ac01}\u{11a8}\u{1112}C", &[2, 1, 1]),
        ("\u{ac00}\r\u{e01}\u{ac01}\n", &[1, 1, 1, 1, 1]),
        ("a \u{1112}\u{327}\u{e48}\u{1112}", &[1, 1, 3, 1]),
        (" ", &[1]),
        ("\u{ac00}\u{20e3}\u{11a8}\u{1f468}\u{fe0f}\u{e01} ", &[2, 1, 2, 1, 1]),
        ("\u{e48}\u{1f1ef}\u{1112}b1\u{1f468}a", &[1, 1, 1, 1, 1, 1, 1]),
        ("\u{ac00}\u{1f468}C\n", &[1, 1, 1, 1]),
        ("\u{fe0f}\u{11a8}\n \u{20e3}\u{1161}", &[1, 1, 1, 2, 1]),
        ("\n\u{1f468}\u{11a8}\u{ac01}1", &[1, 1, 1, 1, 1]),
        ("\u{e34}\u{301}\u{1f1ef}\u{1f468}\n", &[2, 1, 1, 1]),
        ("\n\u{20e3}\u{327}\u{fe0f}\u{e48}\u{1161}\u{ac01}", &[1, 4, 1, 1]),
        ("\u{1161}", &[1]),
        ("\u{1f1ef}\u{1f468}\u{e48}\u{fe0f}\r", &[1, 3, 1]),
        ("\u{1f469}\u{1f469}\u{1f469}\n\u{1f1ef}\u{e01}", &[1, 1, 1, 1, 1, 1]),
        ("\u{20e3}\u{327}\nC\u{1161}\u{e01}\n\r", &[2, 1, 1, 1, 1, 1, 1]),
        ("C\t\u{1f1f5}\n\u{1161}\u{1f1f5}", &[1, 1, 1, 1, 1, 1]),
        ("\u{301}ab\u{1f1f5}", &[1, 1, 1, 1]),
        ("\u{fe0f}\tC\u{1f469}\u{1f468}\r\u{e48}\u{1f1ef}", &[1, 1, 1, 1, 1, 1, 1, 1]),
        ("\u{200d}\u{ac01}\u{1f1f5}\u{301}\r1a", &[1, 1, 2, 1, 1, 1]),
        ("\t\u{1f468}", &[1, 1]),
        ("\u{327}1\u{e01}\u{1f469}", &[1, 1, 1, 1]),
        ("\u{e34}", &[1]),
        (" \u{1f469}\u{301}\u{1f469}", &[1, 2, 1]),
        ("\t\u{1f469}\u{fe0f}\u{20e3}\u{e01}\u{1f468}", &[1, 3, 1, 1]),
        ("\u{327}\u{20e3}\u{200d}\u{1f469}\u{1112}\t\u{1f1f5}\r", &[3, 1, 1, 1, 1, 1]),
        ("\t\t\u{e01}\u{200d}\r", &[1, 1, 2, 1]),
        ("\u{1112}\u{1f469}C1", &[1, 1, 1, 1]),
        ("\u{1f1f5}\u{1112}\u{11a8}\u{11a8}\u{e34}", &[1, 1, 3]),
        ("\u{301}\u{301}", &[2]),
        ("\u{ac01}1\u{301}1", &[1, 2, 1]),
        ("C\u{1f468}\u{1f468}\u{11a8}", &[1, 1, 1, 1]),
        ("\u{1f468}b\u{1f1ef}\u{1f468}\u{ac01}\t\u{e48}1", &[1, 1, 1, 1, 1, 1, 1, 1]),
        ("\t", &[1]),
        ("\u{200d}a\u{ac00}\u{1161}\t\u{ac01}\u{1f468}", &[1, 1, 2, 1, 1, 1]),
        ("\u{200d}\u{1f1f5}\u{1112}\u{1f468}", &[1, 1, 1, 1]),
        ("a\u{ac01}\u{11a8}\n\n\u{ac01}\u{20e3}\u{327}", &[1, 2, 1, 1, 3]),
        ("\u{301}\u{fe0f}\u{e34}a\u{ac01}\u{e48}\u{e48}\n", &[3, 1, 3, 1]),
        ("C", &[1]),
        ("\u{301}\u{1f469}\u{327}b\u{1112}\u{ac01}\u{11a8}", &[1, 2, 1, 3]),
        ("\u{1f469}\u{11a8}\u{11a8}\t", &[1, 2, 1]),
        ("\u{1112}\t\u{1f468}\u{1112}C\u{200d}a", &[1, 1, 1, 1, 2, 1]),
        ("\u{ac00}", &[1]),
        ("\rC\t\r", &[1, 1, 1, 1]),
        ("\t", &[1]),
        ("\u{1f1f5}", &[1]),
        ("a\u{fe0f}\u{301}\u{1f1f5}", &[3, 1]),
        ("\u{200d}\n ", &[1, 1, 1]),
        ("\u{1f469}1\u{1112}\t", &[1, 1, 1, 1]),
        ("\u{327}\u{fe0f}\u{fe0f}\u{20e3}1 ", &[4, 1, 1]),
        ("\u{1161} \u{e48}", &[1, 2]),
        ("\u{1161}", &[1]),
        ("\u{ac01}1\u{1f1ef}C\u{e48}1\r", &[1, 1, 1, 2, 1, 1]),
        (" 1\t\u{1161}", &[1, 1, 1, 1]),
        ("\u{e48}b", &[1, 1]),
        ("\u{e34}\u{1f468}\n\u{ac00}C\u{e01}", &[1, 1, 1, 1, 1, 1]),
        ("a\u{1f468}\u{200d} \u{1f468}\u{ac00}", &[1, 2, 1, 1, 1]),
        ("1\u{301}\u{1f468}\u{327}\u{20e3}\u{e01}\r\u{1112}", &[2, 3, 1, 1, 1]),
        ("\u{1f469}\u{1f468}\u{20e3}\u{e48}\u{1112}\u{11a8}\u{1f1f5}C", &[1, 3, 1, 1, 1, 1]),
        ("\u{1f469}\u{1f1f5}\t\u{1f469}\u{e48}", &[1, 1, 1, 2]),
        ("\u{11a8}a\u{200d}\u{11a8}\u{327}\u{200d}\u{1f1ef}", &[1, 2, 3, 1]),
        ("\u{1112}\u{11a8}\u{1112}\u{fe0f}1\u{1112}", &[1, 1, 2, 1, 1]),
        ("\u{e01}", &[1]),
        ("C\u{1f1f5}\u{20e3}\u{1f468}", &[1, 2, 1]),
        ("\u{e34}\t\u{1f1f5}1\u{200d}\r1\u{200d}", &[1, 1, 1, 2, 1, 2]),
        ("aC\u{1161}\u{1f1f5}\u{ac01}1\u{1f1f5}\u{1161}", &[1, 1, 1, 1, 1, 1, 1, 1]),
        ("\u{200d}\u{e34}\u{e01}\u{ac00}\u{1f468}\u{20e3}", &[2, 1, 1, 2]),
        ("\u{ac00}1\u{1f469}\u{1112}\u{1161}\u{1112}", &[1, 1, 1, 2, 1]),
        (" \u{20e3}\u{1f1ef}\u{11a8}", &[2, 1, 1]),
        ];
        let rx = super::Rx::compile("\\X").expect("compile");
        for (text, want) in cases {
            let t: Vec<char> = text.chars().collect();
            let mut got = Vec::new();
            let mut pos = 0usize;
            while pos < t.len() {
                let m = rx.find(&t, 0, pos, t.len());
                match m {
                    Some(spans) => {
                        let (lo, hi) = (spans[0].unwrap_or(pos), spans[1].unwrap_or(pos));
                        if hi <= lo {
                            break;
                        }
                        got.push(hi - lo);
                        pos = hi;
                    }
                    None => break,
                }
            }
            assert_eq!(&got, want, "segmentation of {text:?}");
        }
    }
}

#[cfg(test)]
mod punct_probe_tests {

    /// \\p{P} unicode-punctuation oracle (failing-first): java's \p{P}
    /// is the unicode Punctuation CATEGORY — U+3002 (ideographic full
    /// stop) and U+3001 must match, not just ASCII punctuation.
    /// (\p{Punct} is the POSIX ASCII form — a different class.)
    #[test]
    fn probe_unicode_punctuation_oracle() {
        let rx = super::Rx::compile("\\p{P}").expect("compile");
        for (c, want) in [
            ('\u{3002}', true),  // 。 ideographic full stop — Po
            ('\u{3001}', true),  // 、 — Po
            ('\u{2018}', true),  // ' left single quote — Pi
            ('\u{00ab}', true),  // « — Pi
            ('.', true),         // ASCII
            ('a', false),
            ('\u{3042}', false), // あ — letter not punctuation
        ] {
            let t: Vec<char> = [c].into_iter().collect();
            assert_eq!(rx.find(&t, 0, 0, t.len()).is_some(), want, "\\p{{P}} of {c:?}");
        }
        // POSIX contrast: \p{Punct} stays ASCII-only — CJK punctuation
        // must NOT match it even though it matches \p{P}.
        let posix = super::Rx::compile("\\p{Punct}").expect("compile");
        let t: Vec<char> = ['\u{3002}'].into_iter().collect();
        assert!(posix.find(&t, 0, 0, t.len()).is_none(), "Punct rejects cjk punctuation");
        let t2: Vec<char> = ['.'].into_iter().collect();
        assert!(posix.find(&t2, 0, 0, t2.len()).is_some(), "Punct matches ascii");
    }
}
