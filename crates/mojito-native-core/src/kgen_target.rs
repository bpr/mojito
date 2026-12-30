//! The fields of a compilation target as a program reads them, upstream's
//! `#kgen.target` attribute.

use std::fmt;

/// The stdlib plugin a target that names none selects, upstream's
/// `DefaultPlugin.name`.
pub const DEFAULT_STDLIB_PLUGIN: &str = "default";

/// What `target_get_field` reads of a target: a `!kgen.string` or an `index`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetField {
    Text(String),
    Index(i64),
}

/// Upstream's `#kgen.target<…>` attribute: a compilation target's fields.
///
/// `#kgen.param.expr<target_get_field>` and
/// `#kgen.param.expr<target_has_feature>` read them ([`Self::field`],
/// [`Self::has_feature`]). The `opaque_plugin` payload only the GPU
/// targets spell is not read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KgenTarget {
    pub triple: String,
    /// The name of the stdlib plugin the target selects, `default` where
    /// the attribute omits it.
    pub stdlib_plugin: String,
    /// The CPU name (`skylake`, `x86-64`).
    pub arch: String,
    /// The effective feature list, each item `+name` or `-name`, joined
    /// with `,`.
    pub features: String,
    pub data_layout: String,
    pub index_bit_width: i64,
    pub simd_bit_width: i64,
}

impl KgenTarget {
    /// The `#kgen.target` attribute's field names, in its spelling's order.
    pub const FIELDS: [&'static str; 6] = [
        "triple",
        "arch",
        "features",
        "data_layout",
        "index_bit_width",
        "simd_bit_width",
    ];

    /// The fields a `#kgen.target` attribute may omit, each with the value
    /// it then reads.
    pub const OPTIONAL_FIELDS: [(&'static str, &'static str); 1] =
        [("stdlib_plugin", DEFAULT_STDLIB_PLUGIN)];

    /// The value `target_get_field` reads for `name`: a `!kgen.string`
    /// for `triple`, `arch`, and the triple's `triple_arch` and `os`
    /// components (`unknown` where the triple has none), and an `index`
    /// for the bit widths. `None` for any other name. `triple_arch` is
    /// the canonical architecture name, so `arm64` reads `aarch64` and
    /// `i686` reads `i386`.
    pub fn field(&self, name: &str) -> Option<TargetField> {
        let component = |at: usize| {
            self.triple
                .split('-')
                .nth(at)
                .filter(|part| !part.is_empty())
                .unwrap_or("unknown")
                .to_string()
        };
        Some(match name {
            "triple" => TargetField::Text(self.triple.clone()),
            "stdlib_plugin" => TargetField::Text(self.stdlib_plugin.clone()),
            "arch" => TargetField::Text(self.arch.clone()),
            "triple_arch" => TargetField::Text(canonical_triple_arch(&component(0)).to_string()),
            "os" => TargetField::Text(component(2)),
            "index_bit_width" => TargetField::Index(self.index_bit_width),
            "simd_bit_width" => TargetField::Index(self.simd_bit_width),
            _ => return None,
        })
    }

    /// Whether `target_get_field` reads a field `name` ([`Self::field`]).
    pub fn reads_field(name: &str) -> bool {
        matches!(
            name,
            "triple"
                | "stdlib_plugin"
                | "arch"
                | "triple_arch"
                | "os"
                | "index_bit_width"
                | "simd_bit_width"
        )
    }

    /// Whether `target_get_field` reads `name` as an `index`, not a
    /// `!kgen.string`.
    pub fn is_index_field(name: &str) -> bool {
        matches!(name, "index_bit_width" | "simd_bit_width")
    }

    /// Whether the feature list holds `+name`, as `target_has_feature`
    /// answers: literal membership, with no implication between features.
    pub fn has_feature(&self, name: &str) -> bool {
        self.features
            .split(',')
            .any(|feature| feature.strip_prefix('+') == Some(name))
    }

    /// Parse the body of a `#kgen.target<…>` attribute: each field once,
    /// `name = value`, the strings quoted and the widths integers, an
    /// optional one ([`Self::OPTIONAL_FIELDS`]) taking its default when
    /// omitted.
    pub fn parse(body: &str) -> Option<Self> {
        let mut target = Self {
            triple: String::new(),
            stdlib_plugin: DEFAULT_STDLIB_PLUGIN.to_string(),
            arch: String::new(),
            features: String::new(),
            data_layout: String::new(),
            index_bit_width: 0,
            simd_bit_width: 0,
        };
        let mut seen = Vec::new();
        let mut rest = body.trim();
        while !rest.is_empty() {
            let (name, after) = rest.split_once('=')?;
            let name = name.trim();
            let after = after.trim_start();
            let (value, after) = match after.strip_prefix('"') {
                Some(quoted) => {
                    let end = quoted.find('"')?;
                    (&quoted[..end], &quoted[end + 1..])
                }
                None => after.split_at(after.find(',').unwrap_or(after.len())),
            };
            let optional = Self::OPTIONAL_FIELDS
                .iter()
                .any(|(optional, _)| *optional == name);
            if !(Self::FIELDS.contains(&name) || optional) || seen.contains(&name) {
                return None;
            }
            seen.push(name);
            match name {
                "triple" => target.triple = value.to_string(),
                "stdlib_plugin" => target.stdlib_plugin = value.to_string(),
                "arch" => target.arch = value.to_string(),
                "features" => target.features = value.to_string(),
                "data_layout" => target.data_layout = value.to_string(),
                "index_bit_width" => target.index_bit_width = value.trim().parse().ok()?,
                _ => target.simd_bit_width = value.trim().parse().ok()?,
            }
            let after = after.trim_start();
            rest = after.strip_prefix(',').unwrap_or(after).trim_start();
        }
        Self::FIELDS
            .iter()
            .all(|field| seen.contains(field))
            .then_some(target)
    }
}

impl fmt::Display for KgenTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "#kgen.target<triple = {:?}, stdlib_plugin = {:?}, arch = {:?}, features = {:?}, \
             data_layout = {:?}, index_bit_width = {}, simd_bit_width = {}>",
            self.triple,
            self.stdlib_plugin,
            self.arch,
            self.features,
            self.data_layout,
            self.index_bit_width,
            self.simd_bit_width
        )
    }
}

/// LLVM's canonical name for a triple's architecture spelling, as the
/// pin's `triple_arch` field reads it.
fn canonical_triple_arch(arch: &str) -> &str {
    match arch {
        "arm64" => "aarch64",
        "arm64_32" => "aarch64_32",
        "amd64" => "x86_64",
        "i486" | "i586" | "i686" | "i786" | "i886" | "i986" => "i386",
        "amdgcn" => "amdgpu",
        _ => arch,
    }
}

#[cfg(test)]
mod tests {
    use super::{KgenTarget, TargetField, canonical_triple_arch};

    const HOST: &str = "triple = \"x86_64-unknown-linux-gnu\", arch = \"skylake\", \
                        features = \"+avx2,+sse4.1,-avx512f\", data_layout=\"\",\
                        index_bit_width = 64,simd_bit_width = 256";
    const EMPTY: &str = "triple = \"\", arch = \"\", features = \"\", data_layout=\"\",\
                         index_bit_width = 0,simd_bit_width = 0";

    #[test]
    fn triple_arch_reads_the_canonical_architecture_name() {
        assert_eq!(canonical_triple_arch("x86_64"), "x86_64");
        assert_eq!(canonical_triple_arch("arm64"), "aarch64");
        assert_eq!(canonical_triple_arch("i686"), "i386");
        assert_eq!(canonical_triple_arch("amdgcn"), "amdgpu");
    }
    /// A field is the attribute's own or a component of its triple, `unknown`
    /// where the triple has none, as the pin's is, and a feature is literal
    /// `+name` membership.
    #[test]
    fn a_target_answers_its_fields_and_features() {
        let [host, empty] = [HOST, EMPTY].map(|body| KgenTarget::parse(body).expect("parses"));
        let text = |text: &str| Some(TargetField::Text(text.to_string()));
        assert_eq!(host.field("triple_arch"), text("x86_64"));
        assert_eq!(host.field("os"), text("linux"));
        assert_eq!(host.field("stdlib_plugin"), text("default"));
        assert_eq!(host.field("simd_bit_width"), Some(TargetField::Index(256)));
        assert_eq!(host.field("features"), None);
        assert_eq!(empty.field("os"), text("unknown"));
        assert_eq!(empty.field("triple"), text(""));
        assert!(host.has_feature("sse4.1"));
        for absent in ["avx512f", "sse4", "avx"] {
            assert!(!host.has_feature(absent), "{absent}");
        }
    }

    /// An attribute's text reads back as the target it spells, an omitted
    /// `stdlib_plugin` as `default`, as at the pin. One missing a required
    /// field, or repeating a field, reads as nothing.
    #[test]
    fn a_targets_text_reads_back() {
        for (spelled, plugin) in [
            (EMPTY.to_string(), "default"),
            (format!("{EMPTY}, stdlib_plugin = \"cuda\""), "cuda"),
        ] {
            let target = KgenTarget::parse(&spelled).expect("parses");
            assert_eq!(target.stdlib_plugin, plugin);
            let text = target.to_string();
            let body = text
                .strip_prefix("#kgen.target<")
                .and_then(|body| body.strip_suffix('>'))
                .expect("the text is the attribute");
            for field in ["stdlib_plugin", "arch"] {
                assert_eq!(KgenTarget::parse(&format!("{body}, {field} = \"x\"")), None);
            }
            assert_eq!(KgenTarget::parse(body), Some(target));
        }
        assert_eq!(KgenTarget::parse("triple = \"\""), None);
    }
}
