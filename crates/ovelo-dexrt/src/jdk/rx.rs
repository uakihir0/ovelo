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
            _ => self.test(c) || self.test(partner),
        }
    }
}

/// Unicode mark subcategories as inclusive char ranges — generated
/// from `java.lang.Character` type data (same provenance as the Nd
/// zero-digit table in io.rs). `\p{M}` unions all three; the `Mn`/`Mc`/
/// `Me` subcategories stay precise like java.util.regex.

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
        b'P' => c.is_ascii_punctuation(),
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
    Bol,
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
    Class {
        neg: bool,
        items: Vec<ClassItem>,
        intersect: Vec<(bool, Vec<ClassItem>)>,
        ci: bool,
    },
    Bol,
    Eol,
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
        while let Some(c) = self.peek() {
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
                Some('u') | Some('x') => {
                    saw = true;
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
        loop {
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
                        Some(b) => b,
                        None => {
                            self.i = save;
                            break;
                        }
                    }
                }
                _ => break,
            };
            let lazy = self.eat('?');
            let _pos = self.eat('+'); // possessive — treat as greedy
            a = Ast::Rep(Box::new(a), min, max, lazy);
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
        let outer = (self.ci, self.ml, self.dotall, self.unix);
        let inner = self.parse_alt()?;
        (self.ci, self.ml, self.dotall, self.unix) = outer;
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
                    let mut ml_delta: Option<bool> = None;
                    let mut dotall_delta: Option<bool> = None;
                    let mut unix_delta: Option<bool> = None;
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
                            'u' | 'x' => {
                                saw_flag = true;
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
                        let outer = (self.ci, self.ml, self.dotall, self.unix);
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
                        let inner = self.parse_alt()?;
                        (self.ci, self.ml, self.dotall, self.unix) = outer;
                        if !self.eat(')') {
                            return Err("unclosed (?flags:)".into());
                        }
                        return Ok(inner);
                    }
                    let _ = save;
                    if self.eat(':') {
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
            // `\z` is the absolute end; `\Z` shares the default `$`
            // leniency of "before one final line terminator" — java
            // keeps both unaffected by the multiline flag.
            Some('z') => Ok(Ast::EolAbs),
            Some('Z') => Ok(Ast::EolLenient(self.unix)),
            Some('n') => Ok(Ast::Char('\n')),
            Some('r') => Ok(Ast::Char('\r')),
            Some('t') => Ok(Ast::Char('\t')),
            Some('f') => Ok(Ast::Char('\x0C')),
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

            Some('0') => Ok(Ast::Char('\0')),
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
            Some('E') => Ok(Ast::Empty),
            Some('p') | Some('P') => {
                let outer_neg = self.p[self.i - 1] == 'P';
                match parse_uclass(self) {
                    Some((k, inner_neg)) => Ok(Ast::Class {
                        neg: false,
                        items: vec![ClassItem::UClass(k, outer_neg != inner_neg)],
                        intersect: Vec::new(),
                        ci: self.ci,
                    }),
                    None => Err("bad \\p category".into()),
                }
            }
            Some(c) => Ok(self.lit_char(c)), // \. \* \\ \/ \- etc, plus letters we don't know
            None => Err("trailing \\".into()),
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
                        if let Some((k, inner_neg)) = parse_uclass(self) {
                            items.push(ClassItem::UClass(k, outer_neg != inner_neg));
                            continue;
                        }
                        return Err("bad \\p in class".into());
                    }
                    Some('n') => lo = '\n',
                    Some('r') => lo = '\r',
                    Some('t') => lo = '\t',
                    Some('f') => lo = '\x0C',
                    Some('u') => {
                        let mut v = 0u32;
                        for _ in 0..4 {
                            match self.next().and_then(|c| c.to_digit(16)) {
                                Some(d) => v = v * 16 + d,
                                None => return Err("bad \\u".into()),
                            }
                        }
                        lo = char::from_u32(v).unwrap_or('\u{FFFD}');
                    }
                    Some(c) => lo = c,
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
                    hi = self.next().unwrap_or(hi);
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

/// Parse a unicode general-category reference after `\\p`/`\\P`:
/// both `\\pL` and `\\p{Lu}`/`\\p{^Lu}` forms. Answers the coarse
/// letter used by [`ClassItem::UClass`] plus the inner negation.
fn parse_uclass(p: &mut Parser) -> Option<(u8, bool)> {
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
        "P" | "Punctuation" | "Punct" => b'P',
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
        _ => return None,
    };
    Some((key, neg))
}

fn emit(a: &Ast, out: &mut Vec<Inst>) {
    match a {
        Ast::Empty => {}
        Ast::Char(c) => out.push(Inst::Char(*c)),
        Ast::Any => out.push(Inst::Any),
        Ast::AnyAll => out.push(Inst::AnyAll),
        Ast::AnyLf => out.push(Inst::AnyLf),
        Ast::BolMl(u) => out.push(Inst::BolMl(*u)),
        Ast::EolMl(u) => out.push(Inst::EolMl(*u)),
        Ast::EolLenient(u) => out.push(Inst::EolLenient(*u)),
        Ast::EolAbs => out.push(Inst::EolAbs),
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
            rest = &inner[end + 1..];
        }
        let chars: Vec<char> = rest.chars().collect();
        let mut p = Parser {
            p: &chars,
            i: 0,
            groups: 0,
            names: Vec::new(),
            ci: caseless,
            ml,
            dotall,
            unix,
        };
        let ast = p.parse_alt()?;
        if p.i < chars.len() {
            return Err(format!("trailing pattern at {}", p.i));
        }
        let mut insts = vec![Inst::Save(0)];
        emit(&ast, &mut insts);
        insts.push(Inst::Save(1));
        insts.push(Inst::Match);
        // Folding is compile-time authoritative: the parser desugars
        // cased literals into case-paired classes wherever the (scoped
        // or global) insensitive flag applies, so the runtime flag is
        // pinned off — otherwise global folding would re-fold literals
        // a `(?-i)` scope explicitly excluded.
        Ok(Rx {
            insts,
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
    ) {
        if !seen.insert(pc) {
            return;
        }
        match &insts[pc] {
            Inst::Jmp(x) => Self::add(insts, caseless, nslots, list, seen, *x, sp, saves, lo, hi, ahi, text),
            Inst::Split(x, y) => {
                Self::add(insts, caseless, nslots, list, seen, *x, sp, saves, lo, hi, ahi, text);
                Self::add(insts, caseless, nslots, list, seen, *y, sp, saves, lo, hi, ahi, text);
            }
            Inst::Save(i) => {
                let mut s = (*saves.clone()).clone();
                s[*i] = Some(sp);
                Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, &std::rc::Rc::new(s), lo, hi, ahi, text);
            }
            Inst::Bol => {
                if sp == lo {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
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
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
                }
            }
            Inst::EolAbs => {
                if sp == ahi {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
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
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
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
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
                }
            }
            Inst::WordB(want) => {
                let w = |c: char| c.is_alphanumeric() || c == '_';
                let a = sp > 0 && w(text[sp - 1]);
                let b = sp < text.len() && w(text[sp]);
                if (a != b) == *want {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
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
                // whose match ends exactly here. Capture slots of the
                // inner run are discarded — groups inside lookarounds
                // keep their numbering but do not propagate captures.
                let hit = if *ahead {
                    Self::run_in(prog, caseless, nslots, text, lo, sp, hi, ahi, true, false)
                        .is_some()
                } else {
                    // Scan hi truncates at the assertion position so the
                    // lookbehind consumes nothing past it, but anchors
                    // inside read the real end of input through ahi.
                    (lo..=sp).rev().any(|s0| {
                        Self::run_in(prog, caseless, nslots, text, lo, s0, sp, ahi, true, true)
                            .is_some()
                    })
                };
                if hit == *positive {
                    Self::add(insts, caseless, nslots, list, seen, pc + 1, sp, saves, lo, hi, ahi, text);
                }
            }
            _ => list.push((pc, saves.clone())),
        }
    }

    /// Leftmost-first search for a match starting at or after `from`
    /// (inside region `lo..hi`). `anchored` pins the start to `from`;
    /// `full` additionally requires the match to end at `hi`.
    #[allow(clippy::too_many_arguments)]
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
                Self::add(insts, caseless, nslots, &mut clist, &mut seen, 0, sp, &init, lo, hi, ahi, text);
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
    let mut out: Vec<String> = Vec::new();
    let mut last = 0usize;
    let mut from = 0usize;
    let mut matched = false;
    while from <= n && (limit <= 0 || (out.len() as i32) < limit - 1) {
        let Some(m) = rx.find(&chars, 0, from, n) else {
            break;
        };
        matched = true;
        let s = m.first().copied().flatten().unwrap_or(0);
        let e = m.get(1).copied().flatten().unwrap_or(s);
        if e == s && s == last && !out.is_empty() {
            from = s + 1;
            continue;
        }
        out.push(chars[last..s].iter().collect());
        last = e;
        from = if e == s { e + 1 } else { e };
    }
    out.push(chars[last..].iter().collect());
    // Java strips trailing empty fields only when a split actually
    // occurred — the no-match fast path keeps "" as a sole element,
    // while ",".split(",") strips down to an empty array.
    if limit == 0 && matched {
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
        // Zero-width pattern still terminates (Java yields a leading
        // empty element for "" matching at position 0).
        assert_eq!(
            regex_split("", "ab", 0),
            vec!["".to_string(), "a".to_string(), "b".to_string()]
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
}
