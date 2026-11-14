pub const WIN_EXCLUDE_MONITOR: &str = "ExcludeClipboardContentFromMonitorProcessing";
pub const WIN_CAN_INCLUDE_HISTORY: &str = "CanIncludeInClipboardHistory";
pub const WIN_CLIPBOARD_VIEWER_IGNORE: &str = "Clipboard Viewer Ignore";
pub const ANDROID_EXTRA_IS_SENSITIVE: &str = "android.content.extra.IS_SENSITIVE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SensitiveRules {
    pub exclude_windows_formats: bool,
    pub exclude_android_sensitive: bool,
    pub filter_card_numbers: bool,
}

impl SensitiveRules {
    pub fn standard() -> Self {
        Self {
            exclude_windows_formats: true,
            exclude_android_sensitive: true,
            filter_card_numbers: true,
        }
    }

    pub fn is_sensitive_format(format_name: &str) -> bool {
        format_name == WIN_EXCLUDE_MONITOR
            || format_name == WIN_CLIPBOARD_VIEWER_IGNORE
            || format_name == WIN_CAN_INCLUDE_HISTORY
    }

    pub fn is_credit_card(text: &str) -> bool {
        let trimmed = text.trim();
        if !trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
        {
            return false;
        }
        let cleaned: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
        if cleaned.len() < 13 || cleaned.len() > 19 {
            return false;
        }

        let mut sum = 0;
        let mut double = false;
        for c in cleaned.chars().rev() {
            let digit = c.to_digit(10).unwrap();
            let val = if double {
                let d = digit * 2;
                if d > 9 { d - 9 } else { d }
            } else {
                digit
            };
            sum += val;
            double = !double;
        }
        sum % 10 == 0
    }

    pub fn should_exclude_text(&self, text: &str) -> bool {
        self.filter_card_numbers && Self::is_credit_card(text)
    }

    pub fn should_exclude_payload(&self, payload: &crate::model::ClipboardPayload) -> bool {
        match payload {
            crate::model::ClipboardPayload::Text(text) => self.should_exclude_text(text),
            crate::model::ClipboardPayload::Link(url) => self.should_exclude_text(url),
            crate::model::ClipboardPayload::Html { html, plain_text } => {
                if plain_text
                    .as_deref()
                    .is_some_and(|plain| self.should_exclude_text(plain))
                {
                    return true;
                }
                self.should_exclude_text(html)
            }
            crate::model::ClipboardPayload::Image { .. } => false,
            crate::model::ClipboardPayload::Files { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_sensitive_formats() {
        assert!(SensitiveRules::is_sensitive_format(
            "ExcludeClipboardContentFromMonitorProcessing"
        ));
        assert!(SensitiveRules::is_sensitive_format(
            "Clipboard Viewer Ignore"
        ));
        assert!(SensitiveRules::is_sensitive_format(
            "CanIncludeInClipboardHistory"
        ));
        assert!(!SensitiveRules::is_sensitive_format("CF_UNICODETEXT"));
    }

    #[test]
    fn credit_card_luhn_detection() {
        assert!(SensitiveRules::is_credit_card("4532015112830366"));
        assert!(SensitiveRules::is_credit_card("4532-0151-1283-0366"));
        assert!(!SensitiveRules::is_credit_card("4532015112830367"));
        assert!(!SensitiveRules::is_credit_card("just plain text"));
    }
}
