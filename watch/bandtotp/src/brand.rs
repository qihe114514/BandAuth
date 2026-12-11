#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Brand {
    pub(crate) mark: &'static str,
    pub(crate) color: u32,
    pub(crate) logo_path: Option<&'static [u8]>,
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) logo_bytes: Option<&'static [u8]>,
}

struct Entry {
    brand: Brand,
    names: &'static [&'static str],
    domains: &'static [&'static str],
}

macro_rules! brand {
    ($icon:literal, $mark:literal, $color:literal, [$($name:literal),* $(,)?], [$($domain:literal),* $(,)?]) => {
        Entry {
            brand: Brand {
                mark: $mark,
                color: $color,
                logo_path: Some(concat!($icon, ".bin\0").as_bytes()),
                #[cfg(any(test, target_arch = "wasm32"))]
                logo_bytes: Some(include_bytes!(concat!("../assets/brands/", $icon, ".bin"))),
            },
            names: &[$($name),*],
            domains: &[$($domain),*],
        }
    };
}

macro_rules! mark {
    ($mark:literal, $color:literal, [$($name:literal),* $(,)?], [$($domain:literal),* $(,)?]) => {
        Entry {
            brand: Brand { mark: $mark, color: $color, ..DEFAULT },
            names: &[$($name),*],
            domains: &[$($domain),*],
        }
    };
}

const DEFAULT: Brand = Brand {
    mark: "2F",
    color: 0xA3ADB7,
    logo_path: None,
    #[cfg(any(test, target_arch = "wasm32"))]
    logo_bytes: None,
};

static BRANDS: &[Entry] = &[
    brand!(
        "alipay",
        "AP",
        0x42AAFF,
        ["Alipay", "支付宝"],
        ["alipay.com"]
    ),
    brand!(
        "amazon",
        "AM",
        0xFFB347,
        ["Amazon", "Amazon.com", "Amazon Japan", "亚马逊"],
        [
            "amazon.com",
            "amazon.co.jp",
            "amazon.co.uk",
            "amazon.de",
            "amazon.fr",
            "amazon.cn"
        ]
    ),
    brand!(
        "apple",
        "AP",
        0xF5F5F7,
        ["Apple", "Apple ID", "Apple Account", "iCloud"],
        ["apple.com", "icloud.com"]
    ),
    brand!(
        "atlassian",
        "AT",
        0x6BA5FF,
        ["Atlassian", "Confluence"],
        ["atlassian.com", "atlassian.net"]
    ),
    brand!(
        "aws",
        "AW",
        0xFFB347,
        ["AWS", "Amazon Web Services", "AWS IAM Identity Center"],
        ["aws.amazon.com", "amazonaws.com", "awsapps.com"]
    ),
    brand!("behance", "BE", 0x6B9EFF, ["Behance"], ["behance.net"]),
    brand!(
        "bilibili",
        "BI",
        0xFF85B3,
        ["Bilibili", "哔哩哔哩", "哔哩哔哩弹幕网"],
        ["bilibili.com", "b23.tv"]
    ),
    brand!(
        "bitbucket",
        "BB",
        0x6BA5FF,
        ["Bitbucket"],
        ["bitbucket.org"]
    ),
    brand!(
        "bluesky",
        "BS",
        0x62B1FF,
        ["Bluesky"],
        ["bsky.app", "bsky.social"]
    ),
    brand!(
        "brave",
        "BR",
        0xFF7852,
        ["Brave", "Brave Rewards"],
        ["brave.com"]
    ),
    brand!(
        "cloudflare",
        "CF",
        0xFFAA5A,
        ["Cloudflare"],
        ["cloudflare.com", "cloudflareaccess.com"]
    ),
    brand!("codepen", "CP", 0xF1F1F3, ["CodePen"], ["codepen.io"]),
    brand!("dev", "DEV", 0xF1F1F3, ["DEV Community", "DEV"], ["dev.to"]),
    brand!(
        "deviantart",
        "DA",
        0x72FA9A,
        ["DeviantArt"],
        ["deviantart.com"]
    ),
    brand!(
        "digital-ocean",
        "DO",
        0x5DA3FF,
        ["DigitalOcean", "Digital Ocean"],
        ["digitalocean.com"]
    ),
    brand!(
        "discord",
        "DC",
        0x9099FF,
        ["Discord"],
        ["discord.com", "discordapp.com"]
    ),
    brand!(
        "docker",
        "DO",
        0x69B3FF,
        ["Docker", "Docker Hub"],
        ["docker.com", "docker.io"]
    ),
    brand!("dribbble", "DR", 0xFF88B1, ["Dribbble"], ["dribbble.com"]),
    brand!("dropbox", "DB", 0x689FFF, ["Dropbox"], ["dropbox.com"]),
    brand!(
        "facebook",
        "FB",
        0x72AAFF,
        ["Facebook"],
        ["facebook.com", "fb.com"]
    ),
    brand!("figma", "FI", 0xFF8E76, ["Figma", "FigJam"], ["figma.com"]),
    brand!(
        "firefox-browser",
        "FF",
        0xFF9270,
        ["Firefox", "Firefox Accounts", "Mozilla", "Mozilla Accounts"],
        ["firefox.com", "mozilla.org", "mozilla.com"]
    ),
    brand!("flickr", "FL", 0xFC81BD, ["Flickr"], ["flickr.com"]),
    brand!(
        "github",
        "GH",
        0xF1F1F3,
        ["GitHub", "GitHub Enterprise", "GitHub.com"],
        ["github.com", "github.dev", "github.io"]
    ),
    brand!(
        "gitlab",
        "GL",
        0xFF9771,
        ["GitLab", "GitLab.com"],
        ["gitlab.com", "gitlab.io"]
    ),
    brand!(
        "google",
        "G",
        0x74AAFF,
        [
            "Google",
            "Google Accounts",
            "Google Authenticator",
            "Google Workspace",
            "Gmail",
            "谷歌"
        ],
        [
            "google.com",
            "google.co.uk",
            "google.de",
            "google.fr",
            "google.co.jp",
            "googlemail.com",
            "gmail.com"
        ]
    ),
    brand!(
        "hackerrank",
        "HR",
        0x76E99E,
        ["HackerRank"],
        ["hackerrank.com"]
    ),
    brand!(
        "instagram",
        "IG",
        0xFF88C3,
        ["Instagram"],
        ["instagram.com"]
    ),
    brand!("jira", "JI", 0x6BA5FF, ["Jira"], ["jira.com"]),
    brand!(
        "kickstarter",
        "KS",
        0x78E8A8,
        ["Kickstarter"],
        ["kickstarter.com"]
    ),
    brand!("lastfm", "LF", 0xFF817B, ["Last.fm", "Lastfm"], ["last.fm"]),
    brand!(
        "linkedin",
        "IN",
        0x70B6F2,
        ["LinkedIn", "领英"],
        ["linkedin.com"]
    ),
    brand!(
        "mastodon",
        "MA",
        0xA8A0FF,
        ["Mastodon"],
        ["mastodon.social", "mastodon.online"]
    ),
    brand!("medium", "ME", 0xF1F1F3, ["Medium"], ["medium.com"]),
    brand!(
        "meta",
        "ME",
        0x73ACFF,
        ["Meta", "Meta Account"],
        ["meta.com"]
    ),
    brand!(
        "microsoft",
        "MS",
        0x61BCFA,
        [
            "Microsoft",
            "Microsoft Account",
            "Microsoft Authenticator",
            "Microsoft 365",
            "Microsoft Entra",
            "Azure",
            "Outlook",
            "Office 365",
            "微软"
        ],
        [
            "microsoft.com",
            "microsoftonline.com",
            "live.com",
            "outlook.com",
            "office.com",
            "azure.com",
            "hotmail.com",
            "sharepoint.com"
        ]
    ),
    brand!(
        "npm",
        "NP",
        0xFF817B,
        ["npm", "npmjs"],
        ["npmjs.com", "npmjs.org"]
    ),
    brand!(
        "openai",
        "AI",
        0xF1F1F3,
        ["OpenAI", "ChatGPT"],
        ["openai.com", "chatgpt.com"]
    ),
    brand!("opera", "OP", 0xFF818D, ["Opera"], ["opera.com"]),
    brand!("patreon", "PA", 0xF1F1F3, ["Patreon"], ["patreon.com"]),
    brand!(
        "paypal",
        "PP",
        0x74AAFF,
        ["PayPal"],
        ["paypal.com", "paypal.me"]
    ),
    brand!(
        "pinterest",
        "PI",
        0xFF818D,
        ["Pinterest"],
        ["pinterest.com"]
    ),
    brand!(
        "playstation",
        "PS",
        0x75ACFF,
        ["PlayStation", "PlayStation Network", "PSN", "Sony"],
        ["playstation.com", "sonyentertainmentnetwork.com"]
    ),
    brand!(
        "qq",
        "QQ",
        0xF1F1F3,
        ["QQ", "Tencent QQ", "腾讯 QQ"],
        ["qq.com"]
    ),
    brand!("quora", "QU", 0xFF8C83, ["Quora"], ["quora.com"]),
    brand!(
        "rainyun",
        "RY",
        0xFFD34E,
        ["雨云", "Rain Yun", "Rainyun"],
        ["rainyun.com"]
    ),
    brand!("reddit", "RE", 0xFF905D, ["Reddit"], ["reddit.com"]),
    brand!(
        "rocketchat",
        "RC",
        0xFF828C,
        ["Rocket.Chat", "RocketChat"],
        ["rocket.chat"]
    ),
    brand!(
        "salesforce",
        "SF",
        0x6CCCFA,
        ["Salesforce"],
        ["salesforce.com", "force.com"]
    ),
    brand!(
        "shopify",
        "SH",
        0xB0DC64,
        ["Shopify"],
        ["shopify.com", "myshopify.com"]
    ),
    brand!("slack", "SL", 0xE68DD7, ["Slack"], ["slack.com"]),
    brand!("snapchat", "SC", 0xFFE96B, ["Snapchat"], ["snapchat.com"]),
    brand!(
        "soundcloud",
        "SO",
        0xFF9862,
        ["SoundCloud"],
        ["soundcloud.com"]
    ),
    brand!("spotify", "SP", 0x4BE987, ["Spotify"], ["spotify.com"]),
    brand!(
        "stack-overflow",
        "SO",
        0xFFAE70,
        ["Stack Overflow", "Stack Exchange"],
        ["stackoverflow.com", "stackexchange.com"]
    ),
    brand!(
        "steam",
        "ST",
        0x8BCAFF,
        ["Steam", "Steam Guard", "Valve"],
        ["steampowered.com", "steamcommunity.com"]
    ),
    brand!("stripe", "SP", 0xABA4FF, ["Stripe"], ["stripe.com"]),
    brand!(
        "telegram",
        "TG",
        0x6FCEFA,
        ["Telegram"],
        ["telegram.org", "t.me"]
    ),
    brand!(
        "threads",
        "TH",
        0xF1F1F3,
        ["Threads"],
        ["threads.net", "threads.com"]
    ),
    brand!(
        "tiktok",
        "TT",
        0xF1F1F3,
        ["TikTok", "Douyin", "抖音"],
        ["tiktok.com", "douyin.com"]
    ),
    brand!("trello", "TR", 0x75ACFF, ["Trello"], ["trello.com"]),
    brand!("tumblr", "TU", 0xA0B8D7, ["Tumblr"], ["tumblr.com"]),
    brand!("twitch", "TW", 0xC09AFF, ["Twitch"], ["twitch.tv"]),
    brand!(
        "unity",
        "UN",
        0xF1F1F3,
        ["Unity", "Unity ID"],
        ["unity.com", "unity3d.com"]
    ),
    brand!("vimeo", "VI", 0x66D3FF, ["Vimeo"], ["vimeo.com"]),
    brand!(
        "vk",
        "VK",
        0x77AEFF,
        ["VK", "VK ID", "VKontakte"],
        ["vk.com", "vk.ru"]
    ),
    brand!(
        "weibo",
        "WB",
        0xFF8877,
        ["Weibo", "Sina Weibo", "微博", "新浪微博"],
        ["weibo.com", "weibo.cn"]
    ),
    brand!(
        "weixin",
        "WX",
        0x75E490,
        ["WeChat", "Weixin", "微信", "微信公众平台"],
        ["weixin.qq.com", "wechat.com"]
    ),
    brand!("whatsapp", "WA", 0x73E99B, ["WhatsApp"], ["whatsapp.com"]),
    brand!(
        "wikipedia-w",
        "WI",
        0xF1F1F3,
        ["Wikipedia", "Wikimedia", "维基百科"],
        ["wikipedia.org", "wikimedia.org"]
    ),
    brand!("wix", "WX", 0xF1F1F3, ["Wix"], ["wix.com"]),
    brand!(
        "wordpress",
        "WP",
        0x7CCDEC,
        ["WordPress", "WordPress.com"],
        ["wordpress.com", "wordpress.org"]
    ),
    brand!(
        "x-twitter",
        "X",
        0xF1F1F3,
        ["X", "Twitter", "X (Twitter)"],
        ["x.com", "twitter.com"]
    ),
    brand!(
        "xbox",
        "XB",
        0x7BCD76,
        ["Xbox", "Xbox Live"],
        ["xbox.com", "xboxlive.com"]
    ),
    brand!(
        "yahoo",
        "YA",
        0xBF9CFF,
        ["Yahoo", "Yahoo Mail", "雅虎"],
        ["yahoo.com", "yahoo.co.jp"]
    ),
    brand!(
        "yandex",
        "YA",
        0xFF827F,
        ["Yandex", "Yandex ID"],
        ["yandex.com", "yandex.ru"]
    ),
    brand!(
        "youtube",
        "YT",
        0xFF7878,
        ["YouTube", "YouTube Studio"],
        ["youtube.com", "youtu.be"]
    ),
    brand!("zhihu", "ZH", 0x74AEFF, ["Zhihu", "知乎"], ["zhihu.com"]),
    brand!("zoom", "ZM", 0x74AEFF, ["Zoom"], ["zoom.us", "zoom.com"]),
    mark!(
        "1P",
        0x76A9FF,
        ["1Password"],
        ["1password.com", "1password.eu", "1password.ca"]
    ),
    mark!("AD", 0xFF847E, ["Adobe"], ["adobe.com"]),
    mark!(
        "AL",
        0xFFA370,
        ["Alibaba Cloud", "Aliyun", "阿里云"],
        ["alibabacloud.com", "aliyun.com"]
    ),
    mark!(
        "BN",
        0xFFC46B,
        ["Binance", "币安"],
        ["binance.com", "binance.us"]
    ),
    mark!(
        "BT",
        0x77AEFF,
        ["Battle.net", "Blizzard", "暴雪"],
        ["battle.net", "blizzard.com"]
    ),
    mark!(
        "BW",
        0x77AEFF,
        ["Bitwarden"],
        ["bitwarden.com", "bitwarden.eu"]
    ),
    mark!(
        "EP",
        0xF1F1F3,
        ["Epic Games", "Epic Games Store"],
        ["epicgames.com"]
    ),
    mark!("GE", 0xFF8185, ["Gitee", "码云"], ["gitee.com"]),
    mark!("JB", 0xFF8FB6, ["JetBrains"], ["jetbrains.com"]),
    mark!(
        "PR",
        0xBAABFF,
        ["Proton", "Proton Mail", "ProtonMail", "Proton VPN"],
        ["proton.me", "protonmail.com", "protonvpn.com"]
    ),
    mark!("QU", 0xE5A678, ["Qihu 360", "360", "360账号"], ["360.cn"]),
    mark!(
        "TC",
        0x71C1FF,
        ["Tencent Cloud", "腾讯云"],
        ["cloud.tencent.com", "tencentcloud.com", "qcloud.com"]
    ),
    mark!(
        "UP",
        0x95E57F,
        ["Uplay", "Ubisoft", "Ubisoft Connect"],
        ["ubisoft.com", "uplay.com"]
    ),
];

pub(crate) fn lookup(issuer: &str) -> Brand {
    let issuer = issuer.trim();
    if let Some(entry) = BRANDS.iter().find(|entry| {
        entry
            .names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(issuer))
    }) {
        return entry.brand;
    }

    let Some(host) = issuer_host(issuer) else {
        return DEFAULT;
    };

    BRANDS
        .iter()
        .flat_map(|entry| {
            entry
                .domains
                .iter()
                .map(move |domain| (entry.brand, *domain))
        })
        .filter(|(_, domain)| matches_domain(host.as_bytes(), domain.as_bytes()))
        .max_by_key(|(_, domain)| domain.len())
        .map_or(DEFAULT, |(brand, _)| brand)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn for_each_devbox_logo(
    mut visit: impl FnMut(&'static [u8], &'static [u8]) -> bool,
) -> bool {
    for (index, entry) in BRANDS.iter().enumerate() {
        let (Some(path), Some(bitmap)) = (entry.brand.logo_path, entry.brand.logo_bytes) else {
            continue;
        };
        if BRANDS[..index]
            .iter()
            .any(|previous| previous.brand.logo_path == Some(path))
        {
            continue;
        }
        let Some(name) = path.strip_suffix(b"\0") else {
            return false;
        };
        if !visit(name, bitmap) {
            return false;
        }
    }
    true
}

fn issuer_host(issuer: &str) -> Option<&str> {
    let authority = match issuer.split_once("://") {
        Some((scheme, authority))
            if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") =>
        {
            authority
        }
        Some(_) => return None,
        None => issuer,
    }
    .split(['/', '?', '#'])
    .next()?;
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        Some(_) => return None,
        None => authority,
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        Some(host)
    } else {
        None
    }
}

fn matches_domain(host: &[u8], domain: &[u8]) -> bool {
    let Some(prefix_len) = host.len().checked_sub(domain.len()) else {
        return false;
    };
    (prefix_len == 0 || host[prefix_len - 1] == b'.')
        && host[prefix_len..].eq_ignore_ascii_case(domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_names_and_subdomains() {
        assert_eq!(lookup("  gItHuB \n").mark, "GH");
        assert_eq!(
            lookup("HTTPS://Accounts.Google.COM.:443/path?q=a").mark,
            "G"
        );
        assert_eq!(lookup("哔哩哔哩").mark, "BI");
        assert_eq!(lookup("wechat.com").mark, "WX");
        assert_eq!(lookup("雨云").logo_path, Some(b"rainyun.bin\0".as_slice()));
        assert_eq!(lookup("www.rainyun.com"), lookup("雨云"));
    }

    #[test]
    fn prefers_the_more_specific_brand_domain() {
        assert_eq!(lookup("us-west-2.console.aws.amazon.com").mark, "AW");
        assert_eq!(lookup("weixin.qq.com").mark, "WX");
    }

    #[test]
    fn unknown_and_misleading_hosts_do_not_get_a_logo() {
        for issuer in [
            "",
            "Unlisted",
            "notgithub.com",
            "https://github.com@notgithub.com",
            "github.com.notgithub.com",
            "ftp://github.com",
            "a..github.com",
        ] {
            assert_eq!(lookup(issuer), DEFAULT, "{issuer}");
        }
        assert_eq!(lookup("Bitwarden").mark, "BW");
        assert!(lookup("Bitwarden").logo_path.is_none());
    }

    #[test]
    fn all_catalog_aliases_and_domains_are_reachable() {
        for entry in BRANDS {
            for alias in entry.names.iter().chain(entry.domains) {
                assert_eq!(lookup(alias), entry.brand, "{alias}");
            }
        }
    }

    #[test]
    fn bundled_logos_are_nonempty_lvgl_bitmaps() {
        let mut count = 0;
        for brand in BRANDS.iter().map(|entry| entry.brand) {
            if let (Some(path), Some(bitmap)) = (brand.logo_path, brand.logo_bytes) {
                assert!(!path.contains(&b'/') && path.ends_with(b".bin\0"));
                assert_eq!(
                    &bitmap[..12],
                    &[0x19, 0x10, 0, 0, 52, 0, 52, 0, 208, 0, 0, 0]
                );
                assert_eq!(bitmap.len(), 12 + 52 * 52 * 4);
                let (pixels, _) = bitmap[12..].as_chunks::<4>();
                assert!(pixels.iter().any(|pixel| pixel[3] == 255));
                if path == b"rainyun.bin\0" {
                    assert!(pixels.iter().any(|pixel| pixel[3] == 0));
                }
                assert!(pixels.iter().all(|pixel| pixel[..3] == [255; 3]));
                count += 1;
            }
        }
        assert!(count >= 70);
    }
}
