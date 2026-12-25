use crate::events::{self, BusEvent};
use std::collections::{BTreeMap, HashMap};
#[cfg(windows)]
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use windows::core::{w, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::GetLastError;
#[cfg(windows)]
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS, WINHTTP_OPTION_SECURE_PROTOCOLS,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE,
};
use zime_core::{EngineConfig, KeyboardLayout, ShuangpinScheme};

use crate::logger::log_line;

pub const DEFAULT_GITHUB_REPO_URL: &str = "https://github.com/Zhizhu0/zime-packs";
pub const DEFAULT_RAW_BASE_URL: &str = "https://raw.githubusercontent.com/Zhizhu0/zime-packs/main";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NumberMapPack {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub allow_literal_digits: bool,
    pub number_map: HashMap<char, char>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolMapPack {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub symbol_map: HashMap<String, Vec<String>>,
}

struct PackMeta {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    samples: &'static [&'static str],
}

const KNOWN_PACK_META: &[PackMeta] = &[
    // Base dicts
    PackMeta {
        id: "rime_ice_zh",
        title: "雾凇拼音基础中文词库（推荐）",
        description: "36.8 万高频中文词条与单字读音词频，日常中文输入的核心基础词库。",
        samples: &["你好", "输入法", "机器学习", "今天"],
    },
    PackMeta {
        id: "zh_ext_rime_ice.dict",
        title: "雾凇拼音中文长尾扩展大词库",
        description: "33.3 万中文长尾扩展词条（带精准无调拼音与词频），显著扩充生僻与长词覆盖。",
        samples: &["深度学习", "自然语言处理", "生态系统"],
    },
    PackMeta {
        id: "zh_tencent_rime_ice.dict",
        title: "腾讯大规模互联网中文词频词库",
        description: "98.2 万大规模互联网中文补充词条，覆盖广泛网络词汇与专名（体积较大，按需启用）。",
        samples: &["互联网", "大数据", "人工智能"],
    },
    PackMeta {
        id: "zh_lexicon",
        title: "日常高频对话补充词库",
        description: "轻量级日常高频对话与常用词补充词库（1,791 词）。",
        samples: &["先吃饭", "再干活", "做什么"],
    },
    PackMeta {
        id: "en_wanxiang",
        title: "万象全量英文词频词库（推荐）",
        description: "7.0 万纯 ASCII 英文词频词库，大幅增强中英无模式混输体验。",
        samples: &["algorithm", "architecture", "windows", "keyboard"],
    },
    PackMeta {
        id: "en_common_ext",
        title: "轻量级办公与开发英文词库",
        description: "1,354 条高频办公与开发英文词库，体积小巧加载极快。",
        samples: &["python", "github", "config", "server"],
    },
    PackMeta {
        id: "en_lexicon",
        title: "极简核心英文词库",
        description: "198 条最基础核心英文词条。",
        samples: &["hello", "world", "rust"],
    },
    // N-gram LMs & Prebuilt Release Assets
    PackMeta {
        id: "zh_trigram",
        title: "中文词级语言模型（推荐）",
        description: "约 56.9 MB 中文词级三元语言模型，大幅提升整句语义理解与上下文消歧准确度。",
        samples: &["词级三元模型", "整句语义消歧"],
    },
    PackMeta {
        id: "zh_char_trigram",
        title: "中文字级语言模型（推荐）",
        description: "约 47.7 MB 中文字级三元语言模型，显著优化多音字、词切分边界与生僻字排序。",
        samples: &["字级三元模型", "多音字消歧"],
    },
    PackMeta {
        id: "zime_nlm_14m_int8",
        title: "端侧 14M INT8 神经语言模型（极速高精度）",
        description: "约 13.0 MB 纯 Rust Hybrid DeltaNet+Attention 模型（INT8 量化），极速低延迟生成 Tab ✦ 语境智能建议。",
        samples: &["14M", "INT8", "13.0 MB"],
    },
    PackMeta {
        id: "zime_nlm_14m_q4",
        title: "端侧 14M Q4_0 神经语言模型（超轻量）",
        description: "约 8.3 MB 14M Q4_0 分组 4-bit 量化模型，体积最小、适合低内存与移动端。",
        samples: &["14M", "Q4_0", "8.3 MB"],
    },
    PackMeta {
        id: "zime_nlm_28m_q4",
        title: "端侧 28M Q4_0 神经语言模型（常驻L3）",
        description: "约 16.3 MB 28M Q4_0 分组 4-bit 量化模型，常驻 24MB L3 缓存，兼具 28M 强消歧与轻量化体积。",
        samples: &["28M", "Q4_0", "16.3 MB"],
    },
    PackMeta {
        id: "zime_nlm_28m_int8",
        title: "端侧 28M INT8 神经语言模型（全精度增强）",
        description: "约 27.1 MB 28M INT8 全精度神经词图模型，上下文消歧能力最强，适合桌面端。",
        samples: &["28M", "INT8", "27.1 MB"],
    },
    PackMeta {
        id: "corpus",
        title: "轻量级回退文本语料",
        description: "无二进制模型时的极简文本回退语料（6.7 KB）。",
        samples: &["文本回退"],
    },
    PackMeta {
        id: "emoji_zh",
        title: "常用中文 Emoji 候选映射表",
        description: "兼容 Rime-ice / OpenCC 格式，命中后紧跟原词后一位展示彩色 Emoji（如 蛋 -> 🥚）。",
        samples: &["蛋→🥚", "哈哈→😂", "赞→👍", "火→🔥"],
    },
    PackMeta {
        id: "t9_numpad",
        title: "T9 九键小键盘布局（含 key_groups）",
        description: "标准九键键组映射（2=ABC .. 9=WXYZ），支持用小键盘直接输入全拼/双拼/英文。",
        samples: &["64426→你好", "2=ABC", "9=WXYZ"],
    },
    // Domain packs (16)
    PackMeta {
        id: "zime_basic_common_phrases",
        title: "基础高频成语与日常短语",
        description: "收录高频四字成语、惯用语、现代办公与日常中英混排短语，补强常见固定搭配。",
        samples: &["实事求是", "一举两得", "循序渐进", "精益求精", "一目了然", "未雨绸缪"],
    },
    PackMeta {
        id: "zime_cs_ai_dev",
        title: "计算机、AI 大模型与软件开发",
        description: "覆盖 AI 大模型（LLM/Agent/RAG）、机器学习、云原生、主流语言框架及代码复合词。",
        samples: &["大模型", "检索增强生成", "向量数据库", "注意力机制", "MCP协议", "Kubernetes", "DeepSeek"],
    },
    PackMeta {
        id: "zime_medicine_health",
        title: "医学、临床药理与健康",
        description: "覆盖临床常见疾病、症状诊断、药理学常用药、影像检验项目与医学中英混排术语。",
        samples: &["心肌梗死", "冠状动脉", "心律失常", "阿莫西林", "阿尔茨海默病", "CT增强扫描"],
    },
    PackMeta {
        id: "zime_finance_economics",
        title: "金融、证券投资与财税会计",
        description: "涵盖证券交易、基金量化、宏观经济、财报会计税务、多音字金融术语与常见缩写。",
        samples: &["重仓", "量化交易", "止盈止损", "对冲基金", "调仓换股", "价值投资"],
    },
    PackMeta {
        id: "zime_law_compliance",
        title: "法律、合同与数据合规",
        description: "覆盖民商法、合同法、公司法、诉讼仲裁、劳动法、知识产权与网络安全数据合规。",
        samples: &["个人信息保护法", "不可抗力", "违约责任", "反垄断法", "数据安全法", "知识产权法"],
    },
    PackMeta {
        id: "zime_science_engineering",
        title: "数理化、半导体芯片与工程",
        description: "涵盖数理化基础科学、量子计算、半导体芯片、电子电路通信、机器人与新能源工程。",
        samples: &["傅里叶变换", "贝叶斯定理", "奇异值分解", "量子纠缠", "蒙特卡洛模拟", "凸优化"],
    },
    PackMeta {
        id: "zime_internet_digital_acg",
        title: "互联网运营、数码硬件与热词",
        description: "覆盖互联网产品增长运营、电商指标、消费电子数码硬件、游戏电竞与流行热词。",
        samples: &["私域流量", "千人千面", "漏斗分析", "客单价", "推荐算法", "拉新促活"],
    },
    PackMeta {
        id: "zime_gov_public_security",
        title: "政务服务、公文与公安警务",
        description: "覆盖政务服务、机关公文规范与公安警务实务（一网通办、接处警、反诈等）。",
        samples: &["一网通办", "放管服", "接处警", "一标三实", "情指行一体化", "执法规范化"],
    },
    PackMeta {
        id: "zime_places_diming",
        title: "中国与世界各级地名",
        description: "12.5 万条中国与世界各级行政区划、地名与地理专名（万象 + THUOCL）。",
        samples: &["北京市", "上海市", "深圳市", "杭州市", "长三角", "粤港澳大湾区"],
    },
    PackMeta {
        id: "zime_people_celebrities",
        title: "古今中外历史与当代名人",
        description: "3.2 万条古今中外历史人物与当代名人专名（万象 + THUOCL）。",
        samples: &["钱学森", "袁隆平", "苏轼", "李白", "图灵", "爱因斯坦"],
    },
    PackMeta {
        id: "zime_entertainment_artists",
        title: "影视文娱与演艺明星",
        description: "1.4 万条影视综艺、歌手演员等文娱专名（万象演艺词库）。",
        samples: &["周杰伦", "梁朝伟", "陈奕迅", "林俊杰"],
    },
    PackMeta {
        id: "zime_food_cuisine",
        title: "饮食、菜品与常见食材",
        description: "8,959 条中华各地名菜、特色小吃、甜品饮品与常见食材（THUOCL 饮食）。",
        samples: &["宫保鸡丁", "麻婆豆腐", "佛跳墙", "糖醋里脊", "螺蛳粉", "杨枝甘露"],
    },
    PackMeta {
        id: "zime_idioms_chengyu",
        title: "汉语成语与四字惯用语",
        description: "8,519 条高频汉语成语与四字惯用语（THUOCL 成语）。",
        samples: &["画龙点睛", "世外桃源", "水落石出", "破釜沉舟", "卧薪尝胆", "风华正茂"],
    },
    PackMeta {
        id: "zime_polyphone_fixes",
        title: "高频多音字消歧与异读修正",
        description: "4,955 条高频多音字与易错读短语修正（万象多音/错音 + 雾凇 others）。",
        samples: &["银行", "重创", "调停", "便宜", "长短", "角色"],
    },
    PackMeta {
        id: "zime_zh_en_mixed",
        title: "高频中英数混排与品牌代码词",
        description: "3,867 条真实高频中英数混排、科技品牌与代码缩写词（万象 + 雾凇）。",
        samples: &["iPhone", "Wi-Fi", "B站", "C++", "ChatGPT", "TypeScript"],
    },
    PackMeta {
        id: "zime_car_auto",
        title: "汽车与新能源智能驾驶出行",
        description: "1,794 条汽车品牌、车型部件与新能源智能驾驶热词（THUOCL 汽车）。",
        samples: &["智能驾驶", "激光雷达", "固态电池", "增程式", "涡轮增压", "充电桩"],
    },
    // Game genre packs (9)
    PackMeta {
        id: "zime_game_genre_common",
        title: "全游戏通用黑话",
        description: "所有游戏通用的开黑与社区黑话基础层。",
        samples: &["排位", "上分", "连跪", "挂机", "演员", "BOSS战"],
    },
    PackMeta {
        id: "zime_game_genre_moba",
        title: "MOBA 通用黑话",
        description: "MOBA 类游戏对线、团战、打野等通用术语。",
        samples: &["对线", "补刀", "线权", "越塔", "开团", "拉扯"],
    },
    PackMeta {
        id: "zime_game_genre_autochess",
        title: "自走棋通用黑话",
        description: "自走棋类游戏经济、D牌、羁绊等通用术语。",
        samples: &["追三", "D牌", "吃利息", "锁血", "血入", "天胡"],
    },
    PackMeta {
        id: "zime_game_genre_fps",
        title: "FPS 射击通用黑话",
        description: "第一人称射击游戏枪法、道具、战术通用术语。",
        samples: &["干拉", "架枪", "预瞄", "急停", "压枪", "背闪"],
    },
    PackMeta {
        id: "zime_game_genre_extraction",
        title: "搜打撤通用黑话",
        description: "撤离射击类游戏专属通用黑话（与 FPS 零交集）。",
        samples: &["跑刀", "鼠鼠", "猛攻", "夺舍", "六套", "大红"],
    },
    PackMeta {
        id: "zime_game_genre_battle_royale",
        title: "战术竞技 / 吃鸡通用黑话",
        description: "大逃杀吃鸡类游戏专属通用黑话（与 FPS 零交集）。",
        samples: &["伏地魔", "落地成盒", "跑毒", "决赛圈", "空投", "三级头"],
    },
    PackMeta {
        id: "zime_game_genre_gacha",
        title: "二次元抽卡通用黑话",
        description: "二游抽卡养成、配队、深渊等通用黑话。",
        samples: &["大小保底", "双黄", "专武", "命座", "排轴", "速切"],
    },
    PackMeta {
        id: "zime_game_genre_mmo",
        title: "MMO 副本通用黑话",
        description: "MMORPG 团队副本、开荒、装备分配通用术语。",
        samples: &["团本", "开荒", "伐木", "仇恨", "奶妈", "装等"],
    },
    PackMeta {
        id: "zime_game_genre_soulslike_action",
        title: "动作 / 魂系通用黑话",
        description: "动作与魂系游戏战斗机制与速通社区黑话。",
        samples: &["弹反", "无敌帧", "削韧", "处决", "无伤", "逃课流"],
    },
    // Game titles (22)
    PackMeta { id: "zime_game_lol", title: "英雄联盟 (LOL)", description: "《英雄联盟》专属英雄、装备与赛事黑话。", samples: &["大龙", "小龙", "闪现", "峡谷先锋"] },
    PackMeta { id: "zime_game_honor_of_kings", title: "王者荣耀", description: "《王者荣耀》专属英雄、分路与排位黑话。", samples: &["巅峰赛", "发育路", "对抗路", "风暴龙王"] },
    PackMeta { id: "zime_game_dota2", title: "DOTA2", description: "《DOTA2》专属道具、肉山与战术术语。", samples: &["肉山", "买活", "跳刀", "黑皇杖"] },
    PackMeta { id: "zime_game_tft_jcc", title: "金铲铲之战 / 云顶之弈", description: "《金铲铲之战》与《云顶之弈》专属海克斯与羁绊黑话。", samples: &["海克斯", "金铲铲", "三星五费"] },
    PackMeta { id: "zime_game_valorant", title: "无畏契约 (Valorant)", description: "《无畏契约》专属特工、枪械与点位术语。", samples: &["爆能器", "狂徒", "幻影", "决斗者"] },
    PackMeta { id: "zime_game_cs2", title: "CS2 反恐精英", description: "《CS2》专属经济、地图点位与武器术语。", samples: &["大狙", "长枪局", "沙二", "香蕉道"] },
    PackMeta { id: "zime_game_delta_force", title: "三角洲行动", description: "《三角洲行动》专属干员、烽火地带与地图黑话。", samples: &["零号大坝", "航天基地", "曼德尔砖"] },
    PackMeta { id: "zime_game_arena_breakout_tarkov", title: "暗区突围 / 逃离塔科夫", description: "《暗区突围》与《逃离塔科夫》专属地图与物资黑话。", samples: &["农场", "电视台", "保险箱", "热成像"] },
    PackMeta { id: "zime_game_pubg_peacekeeper", title: "绝地求生 / 和平精英", description: "《绝地求生》与《和平精英》专属地图与装备术语。", samples: &["海岛", "雨林", "信号枪", "满配M4"] },
    PackMeta { id: "zime_game_genshin", title: "原神", description: "《原神》专属角色、圣遗物与深境螺旋黑话。", samples: &["圣遗物", "原石", "深境螺旋", "纠缠之缘"] },
    PackMeta { id: "zime_game_star_rail", title: "崩坏：星穹铁道", description: "《崩坏：星穹铁道》专属命途、遗器与混沌回忆黑话。", samples: &["星琼", "光锥", "混沌回忆", "模拟宇宙"] },
    PackMeta { id: "zime_game_wuthering_waves", title: "鸣潮", description: "《鸣潮》专属声骸、共鸣者与深塔黑话。", samples: &["声骸", "共鸣解放", "逆境深塔"] },
    PackMeta { id: "zime_game_zzz", title: "绝区零", description: "《绝区零》专属邦布、驱动盘与失衡连携黑话。", samples: &["邦布", "驱动盘", "绳匠", "空洞"] },
    PackMeta { id: "zime_game_arknights", title: "明日方舟", description: "《明日方舟》专属干员、危机合约与集成战略黑话。", samples: &["危机合约", "肉鸽", "精二", "合成玉"] },
    PackMeta { id: "zime_game_naraka", title: "永劫无间", description: "《永劫无间》专属振刀、蓄力博弈与武器黑话。", samples: &["振刀", "蓝霸体", "飞索", "聚窟洲"] },
    PackMeta { id: "zime_game_wow", title: "魔兽世界 (WoW)", description: "《魔兽世界》专属大秘境、职业专精与团本术语。", samples: &["大秘境", "艾泽拉斯", "史诗团本", "嗜血"] },
    PackMeta { id: "zime_game_ff14", title: "最终幻想14 (FF14)", description: "《最终幻想14》专属绝本、零式与光之战士黑话。", samples: &["光之战士", "零式", "绝本", "豆芽"] },
    PackMeta { id: "zime_game_monster_hunter", title: "怪物猎人", description: "《怪物猎人》专属武器、部位破坏与护石黑话。", samples: &["登龙", "见切", "断尾", "猫车"] },
    PackMeta { id: "zime_game_elden_ring", title: "艾尔登法环", description: "《艾尔登法环》专属褪色者、战灰与交界地术语。", samples: &["褪色者", "交界地", "赐福", "仿身泪滴"] },
    PackMeta { id: "zime_game_black_myth_wukong", title: "黑神话：悟空", description: "《黑神话：悟空》专属天命人、识破与法术黑话。", samples: &["天命人", "定身术", "铜头铁臂", "识破"] },
    PackMeta { id: "zime_game_minecraft", title: "我的世界 (Minecraft)", description: "《我的世界》专属红石、下界、末地与模组术语。", samples: &["红石", "苦力怕", "末影龙", "附魔台"] },
    PackMeta { id: "zime_game_sky_cotl", title: "光·遇 (Sky)", description: "《光·遇》专属跑图、献祭、先祖与地图景点术语。", samples: &["跑图", "献祭", "复刻先祖", "暴风眼"] },
    // Demos
    PackMeta {
        id: "zime_dev_demo",
        title: "AI 与软件开发示例包",
        description: "轻量示例包，覆盖英文短语、代码复合符号与中英混排开发词条。",
        samples: &["DeepSeek", "Vibe Coding", "Node.js", "C++", "MCP协议", "Rust引擎"],
    },
    PackMeta {
        id: "medical_demo",
        title: "医学术语示例包",
        description: "轻量医学示例包，演示纯词、词+拼音、词+权重、全字段四种格式混写。",
        samples: &["阿莫西林", "布洛芬缓释胶囊", "糖化血红蛋白", "大夫", "CT增强扫描"],
    },
    PackMeta {
        id: "trending_demo",
        title: "网络流行热词示例包",
        description: "轻量热词示例包，收录高频网络流行语与中数混排词条。",
        samples: &["红温", "硬控", "水灵灵地", "松弛感", "电子榨菜", "4090显卡"],
    },
];

fn default_true() -> bool {
    true
}

pub const DEFAULT_JSDELIVR_RAW_BASE_URL: &str =
    "https://cdn.jsdelivr.net/gh/Zhizhu0/zime-packs@main";

/// User-configurable download mirror settings persisted in `<app_root>/config/mirror.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorConfig {
    /// Active preset: `"github"` | `"jsdelivr"` | `"proxy"` | `"custom"`.
    #[serde(default = "default_mirror_preset")]
    pub preset: String,
    /// Optional GitHub acceleration proxy prefix when `preset == "proxy"`,
    /// e.g. `"https://gh-proxy.com/"` (prepended to full GitHub raw/release URLs).
    #[serde(default)]
    pub proxy_prefix: String,
    /// Custom raw base URL when `preset == "custom"`, e.g. `"https://mirror.example.com/zime-packs/main"`.
    #[serde(default)]
    pub custom_raw_base_url: String,
    /// Custom release base URL when `preset == "custom"`, e.g. `"https://mirror.example.com/zime-packs/releases"`.
    #[serde(default)]
    pub custom_release_base_url: String,
    /// Automatically fall back to official GitHub URL if the selected mirror fails.
    #[serde(default = "default_true")]
    pub fallback_to_github: bool,
}

fn default_mirror_preset() -> String {
    "github".to_string()
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            preset: default_mirror_preset(),
            proxy_prefix: String::new(),
            custom_raw_base_url: String::new(),
            custom_release_base_url: String::new(),
            fallback_to_github: true,
        }
    }
}

static ACTIVE_MIRROR: OnceLock<Mutex<MirrorConfig>> = OnceLock::new();

fn mirror_lock() -> &'static Mutex<MirrorConfig> {
    ACTIVE_MIRROR.get_or_init(|| Mutex::new(MirrorConfig::default()))
}

pub fn get_mirror_config() -> MirrorConfig {
    mirror_lock()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn load_mirror_config_from_dir(config_dir: &Path) -> MirrorConfig {
    let path = config_dir.join("mirror.json");
    let cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<MirrorConfig>(&s).ok())
        .unwrap_or_default();
    if let Ok(mut g) = mirror_lock().lock() {
        *g = cfg.clone();
    }
    cfg
}

pub fn save_mirror_config_to_dir(config_dir: &Path, mut cfg: MirrorConfig) -> Result<MirrorConfig, String> {
    cfg.preset = cfg.preset.trim().to_ascii_lowercase();
    if !matches!(
        cfg.preset.as_str(),
        "github" | "jsdelivr" | "proxy" | "custom"
    ) {
        cfg.preset = "github".to_string();
    }
    cfg.proxy_prefix = cfg.proxy_prefix.trim().to_string();
    cfg.custom_raw_base_url = cfg.custom_raw_base_url.trim().trim_end_matches('/').to_string();
    cfg.custom_release_base_url = cfg.custom_release_base_url.trim().trim_end_matches('/').to_string();
    fs::create_dir_all(config_dir).map_err(|e| format!("创建配置目录失败: {}", e))?;
    let path = config_dir.join("mirror.json");
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| format!("序列化镜像配置失败: {}", e))?;
    fs::write(&path, json).map_err(|e| format!("保存 mirror.json 失败: {}", e))?;
    if let Ok(mut g) = mirror_lock().lock() {
        *g = cfg.clone();
    }
    Ok(cfg)
}

pub fn mirror_presets_json() -> serde_json::Value {
    serde_json::json!([
        {
            "id": "github",
            "title": "GitHub 官方源（默认）",
            "description": "直连 GitHub Raw 与 GitHub Releases。"
        },
        {
            "id": "jsdelivr",
            "title": "jsDelivr CDN（文本词库加速）",
            "description": "文本词库与配置走 jsDelivr CDN，N-gram 大模型支持自定义 Release 镜像或回退 GitHub。"
        },
        {
            "id": "proxy",
            "title": "GitHub 镜像代理前缀（自定义）",
            "description": "自动将代理前缀（如 https://your-proxy.example/）拼接到 GitHub Raw 与 Release 链接前。"
        },
        {
            "id": "custom",
            "title": "完全自定义镜像源（OSS / COS / 自建 / 开源镜像）",
            "description": "分别指定 Raw 仓库根地址与 Release 二进制模型根地址。"
        }
    ])
}

fn apply_proxy_prefix(prefix: &str, url: &str) -> String {
    let p = prefix.trim();
    if p.is_empty() {
        return url.to_string();
    }
    if p.ends_with('/') {
        format!("{}{}", p, url)
    } else {
        format!("{}/{}", p, url)
    }
}

pub fn repo_url() -> String {
    std::env::var("ZIME_PACKS_REPO_URL").unwrap_or_else(|_| DEFAULT_GITHUB_REPO_URL.to_string())
}

fn official_raw_base_url() -> String {
    if let Ok(v) = std::env::var("ZIME_PACKS_RAW_BASE_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_RAW_BASE_URL.to_string()
}

fn official_release_base_url() -> String {
    if let Ok(v) = std::env::var("ZIME_PACKS_RELEASE_BASE_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    format!("{}/releases/latest/download", repo_url().trim_end_matches('/'))
}

pub fn raw_base_url() -> String {
    if let Ok(v) = std::env::var("ZIME_PACKS_RAW_BASE_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let m = get_mirror_config();
    match m.preset.as_str() {
        "jsdelivr" => DEFAULT_JSDELIVR_RAW_BASE_URL.to_string(),
        "proxy" if !m.proxy_prefix.is_empty() => apply_proxy_prefix(&m.proxy_prefix, DEFAULT_RAW_BASE_URL),
        "custom" if !m.custom_raw_base_url.is_empty() => m.custom_raw_base_url,
        _ => DEFAULT_RAW_BASE_URL.to_string(),
    }
}

pub fn release_base_url() -> String {
    if let Ok(v) = std::env::var("ZIME_PACKS_RELEASE_BASE_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let official = official_release_base_url();
    let m = get_mirror_config();
    match m.preset.as_str() {
        "jsdelivr" if !m.custom_release_base_url.is_empty() => m.custom_release_base_url,
        "proxy" if !m.proxy_prefix.is_empty() => apply_proxy_prefix(&m.proxy_prefix, &official),
        "custom" if !m.custom_release_base_url.is_empty() => m.custom_release_base_url,
        _ => official,
    }
}

pub fn remote_url_for_rel(rel_path: &str) -> String {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    format!("{}/{}", raw_base_url(), clean)
}

pub fn release_url_for_rel(rel_path: &str) -> String {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    let file_name = clean.rsplit('/').next().unwrap_or(clean);
    format!("{}/{}", release_base_url(), file_name)
}

/// Ordered candidate URLs for downloading `rel_path` (primary configured mirror first,
/// followed by official GitHub fallback when `fallback_to_github` is enabled and distinct).
pub fn candidate_urls_for_asset(packs_root: &Path, rel_path: &str) -> Vec<String> {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    let is_rel = is_release_asset(packs_root, clean);
    let primary = if is_rel {
        release_url_for_rel(clean)
    } else {
        remote_url_for_rel(clean)
    };
    let mut urls = vec![primary.clone()];
    let m = get_mirror_config();
    if m.fallback_to_github {
        let fallback = if is_rel {
            let file_name = clean.rsplit('/').next().unwrap_or(clean);
            format!("{}/{}", official_release_base_url(), file_name)
        } else {
            format!("{}/{}", official_raw_base_url(), clean)
        };
        if fallback != primary {
            urls.push(fallback);
        }
    }
    urls
}

/// Returns `true` if `rel_path` is distributed as a Release binary asset
/// (e.g. `ngram/zh_trigram.bin`, `ngram/zh_char_trigram.bin`) rather than a Git-tracked raw file.
pub fn is_release_asset(packs_root: &Path, rel_path: &str) -> bool {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    let lower = clean.to_ascii_lowercase();
    if lower == "ngram/zh_trigram.bin"
        || lower == "ngram/zh_char_trigram.bin"
        || (lower.starts_with("ngram/") && lower.ends_with(".bin"))
        || lower == "models/zime_nlm_14m_int8.znlm"
        || (lower.starts_with("models/") && lower.ends_with(".znlm"))
    {
        return true;
    }

    let manifest_path = packs_root.join("manifest.json");
    if let Ok(txt) = fs::read_to_string(&manifest_path) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
            if let Some(arr) = val.get("release_assets").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(p) = item.get("path").and_then(|v| v.as_str()) {
                        if p.replace('\\', "/").trim_start_matches('/').eq_ignore_ascii_case(clean) {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub fn remote_url_for_asset(packs_root: &Path, rel_path: &str) -> String {
    if is_release_asset(packs_root, rel_path) {
        release_url_for_rel(rel_path)
    } else {
        remote_url_for_rel(rel_path)
    }
}

/// Join a `/`-separated repo relative path onto `root` using native OS separators.
pub fn join_rel(root: &Path, rel: &str) -> PathBuf {
    let mut out = root.to_path_buf();
    for seg in rel.split(['/', '\\']) {
        if !seg.is_empty() && seg != "." && seg != ".." {
            out.push(seg);
        }
    }
    out
}

/// Strip Windows extended path prefix (`\\?\`) so paths display cleanly in JSON/UI.
pub fn clean_path(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p
    }
}

/// Default per-user data directory (`%LOCALAPPDATA%\ZIME` on Windows, `~/.local/share/zime` on Unix),
/// kept completely separate from program binaries.
pub fn default_user_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let t = local_app.trim();
            if !t.is_empty() {
                return clean_path(PathBuf::from(t).join("ZIME"));
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let t = profile.trim();
            if !t.is_empty() {
                return clean_path(PathBuf::from(t).join("AppData").join("Local").join("ZIME"));
            }
        }
        PathBuf::from(r"C:\ZIMEData")
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            let t = xdg.trim();
            if !t.is_empty() {
                return clean_path(PathBuf::from(t).join("zime"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let t = home.trim();
            if !t.is_empty() {
                #[cfg(target_os = "macos")]
                return clean_path(
                    PathBuf::from(t)
                        .join("Library")
                        .join("Application Support")
                        .join("ZIME"),
                );
                #[cfg(not(target_os = "macos"))]
                return clean_path(PathBuf::from(t).join(".local").join("share").join("zime"));
            }
        }
        PathBuf::from("/tmp/zime")
    }
}

#[cfg(windows)]
fn read_reg_sz(root: HKEY, subkey: PCWSTR, value_name: PCWSTR) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, subkey, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut buf_bytes: u32 = 0;
        let mut val_type = REG_VALUE_TYPE::default();
        if RegQueryValueExW(
            hkey,
            value_name,
            None,
            Some(&mut val_type),
            None,
            Some(&mut buf_bytes),
        )
        .is_err()
            || buf_bytes < 2
            || val_type != REG_SZ
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut wide = vec![0u16; (buf_bytes as usize + 1) / 2];
        let mut read_bytes = buf_bytes;
        let ok = RegQueryValueExW(
            hkey,
            value_name,
            None,
            None,
            Some(wide.as_mut_ptr() as *mut u8),
            Some(&mut read_bytes),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok {
            return None;
        }
        let nul_pos = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        let s = String::from_utf16_lossy(&wide[..nul_pos]).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// Read configured user data directory from platform persistent store (`HKCU/HKLM\Software\ZIME\DataDir` on Windows).
pub fn read_registry_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        read_reg_sz(HKEY_CURRENT_USER, w!(r"Software\ZIME"), w!("DataDir"))
            .or_else(|| read_reg_sz(HKEY_LOCAL_MACHINE, w!(r"Software\ZIME"), w!("DataDir")))
            .map(|s| clean_path(PathBuf::from(s)))
    }
    #[cfg(not(windows))]
    {
        let marker = default_user_data_dir().join(".data_dir");
        fs::read_to_string(marker)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(|s| clean_path(PathBuf::from(s)))
    }
}

/// Persist per-user data directory to platform store (`HKCU\Software\ZIME\DataDir` on Windows).
pub fn write_user_data_dir(dir: &Path) -> Result<(), String> {
    let clean = clean_path(dir.to_path_buf());
    fs::create_dir_all(&clean)
        .map_err(|e| format!("无法创建用户数据目录 {}: {}", clean.display(), e))?;
    #[cfg(windows)]
    {
        let val_w = wide_null(&clean.to_string_lossy());
        let bytes: &[u8] =
            unsafe { std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2) };
        unsafe {
            let mut hkey = HKEY::default();
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                w!(r"Software\ZIME"),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
            .ok()
            .map_err(|e| format!("无法打开注册表 HKCU\\Software\\ZIME: {}", e))?;
            let res = RegSetValueExW(hkey, w!("DataDir"), Some(0), REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            res.ok()
                .map_err(|e| format!("写入用户数据目录到注册表失败: {}", e))?;
        }
    }
    #[cfg(not(windows))]
    {
        let marker = default_user_data_dir().join(".data_dir");
        if let Some(p) = marker.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(&marker, clean.to_string_lossy().as_bytes())
            .map_err(|e| format!("保存用户数据目录指针失败: {}", e))?;
    }
    Ok(())
}

/// Directory containing the running `zime-server.exe` binary.
pub fn current_install_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| clean_path(d.to_path_buf())))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Locate user data root (`user_root`), local downloaded packs cache (`<user_root>/packs`),
/// and persistent user config (`<user_root>/config/zime_config.json`).
///
/// Resolution priority:
/// 1. `ZIME_DATA_DIR` / `ZIME_APP_ROOT` environment variable
/// 2. Cargo unit test binaries (`target/<profile>/deps/`) -> dev workspace root
/// 3. Windows Registry `HKCU\Software\ZIME\DataDir` -> `HKLM\Software\ZIME\DataDir`
/// 4. Dev workspace portable fallback (if running from `dist/` or `target/` inside a source tree)
/// 5. Standard per-user default: `%LOCALAPPDATA%\ZIME`
pub fn locate_paths() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let user_root = if let Some(env_root) = std::env::var("ZIME_DATA_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("ZIME_APP_ROOT")
                .ok()
                .filter(|s| !s.trim().is_empty())
        }) {
        clean_path(PathBuf::from(env_root.trim()))
    } else if let Some(dev_test_root) = detect_cargo_test_workspace_root() {
        dev_test_root
    } else if let Some(reg_dir) = read_registry_data_dir() {
        reg_dir
    } else if let Some(dev_root) = detect_dev_workspace_root() {
        dev_root
    } else {
        default_user_data_dir()
    };

    let packs_root = if let Ok(env_dir) = std::env::var("ZIME_PACKS_DIR") {
        let trimmed = env_dir.trim();
        if !trimmed.is_empty() {
            clean_path(PathBuf::from(trimmed))
        } else {
            user_root.join("packs")
        }
    } else {
        user_root.join("packs")
    };

    fs::create_dir_all(&packs_root)
        .map_err(|e| format!("无法创建本地扩展包下载目录 {}: {}", packs_root.display(), e))?;

    let config_path = user_root.join("config").join("zime_config.json");
    Ok((user_root, packs_root, config_path))
}

fn detect_cargo_test_workspace_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    if !parent.ends_with("deps") {
        return None;
    }
    let root = parent.parent()?.parent()?.parent()?;
    if root.join("Cargo.toml").exists() {
        Some(clean_path(fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())))
    } else {
        None
    }
}

fn detect_dev_workspace_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?.to_path_buf();
    if dir.ends_with("release") || dir.ends_with("debug") {
        dir = dir.parent()?.parent()?.to_path_buf();
    } else if dir.ends_with("dist") {
        dir = dir.parent()?.to_path_buf();
    }
    if dir.join("Cargo.toml").exists() {
        Some(clean_path(fs::canonicalize(&dir).unwrap_or(dir)))
    } else {
        None
    }
}

/// Create a completely unconfigured, empty `EngineConfig` for a fresh install
/// via `zime_core::EngineConfig::empty()`.
/// Contains ZERO bundled dicts, n-gram LMs, shuangpin schemes, number/symbol maps, or layouts.
/// The user must explicitly download and apply resources from GitHub `zime-packs`.
pub fn empty_unconfigured_config(app_root: &Path) -> EngineConfig {
    let mut cfg = EngineConfig::empty();
    cfg.user_model.profile_path = app_root
        .join("data")
        .join("user_profile.json")
        .to_string_lossy()
        .to_string();
    cfg
}

// ============================================================================
// Cross-platform HTTP/HTTPS Downloader (WinHTTP on Windows, curl on Unix)
// ============================================================================

#[cfg(windows)]
fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[cfg(windows)]
struct WinHttpHandle(*mut core::ffi::c_void);

#[cfg(windows)]
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn parse_http_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let trimmed = url.trim();
    let (secure, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("仅支持 http/https URL: {}", trimmed));
    };
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        let parsed = p
            .parse::<u16>()
            .map_err(|_| format!("无效端口号: {}", authority))?;
        (h.to_string(), parsed)
    } else {
        (authority.to_string(), if secure { 443 } else { 80 })
    };
    if host.is_empty() {
        return Err(format!("无效主机名: {}", trimmed));
    }
    Ok((secure, host, port, path_and_query.to_string()))
}

/// Normalize proxy string into WinHTTP `NAMED_PROXY` format (`host:port` without `http://`).
/// Returns `None` if proxy is empty or SOCKS (so WinHTTP falls back to automatic proxy).
fn normalize_winhttp_proxy(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("socks") {
        return None;
    }
    if trimmed.contains('=') {
        let mut https_val = None;
        let mut http_val = None;
        for part in trimmed.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                let kl = k.trim().to_ascii_lowercase();
                let vt = v
                    .trim()
                    .trim_start_matches("http://")
                    .trim_start_matches("https://")
                    .trim_end_matches('/');
                if vt.is_empty() {
                    continue;
                }
                match kl.as_str() {
                    "https" => https_val = Some(vt.to_string()),
                    "http" => http_val = Some(vt.to_string()),
                    _ => {}
                }
            }
        }
        return https_val.or(http_val);
    }
    let stripped = trimmed
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

/// Detect explicit env proxy (`HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`) or Windows Internet Settings proxy.
fn detect_winhttp_proxy() -> Option<String> {
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        if let Ok(val) = std::env::var(key) {
            if let Some(norm) = normalize_winhttp_proxy(&val) {
                return Some(norm);
            }
        }
    }

    #[cfg(not(windows))]
    {
        None
    }

    #[cfg(windows)]
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }

        let mut enable: u32 = 0;
        let mut enable_len: u32 = std::mem::size_of::<u32>() as u32;
        let mut val_type = REG_VALUE_TYPE::default();
        let enabled_ok = RegQueryValueExW(
            hkey,
            w!("ProxyEnable"),
            None,
            Some(&mut val_type),
            Some(&mut enable as *mut u32 as *mut u8),
            Some(&mut enable_len),
        )
        .is_ok()
            && val_type == REG_DWORD
            && enable != 0;

        if !enabled_ok {
            let _ = RegCloseKey(hkey);
            return None;
        }

        let mut buf_bytes: u32 = 0;
        let mut str_type = REG_VALUE_TYPE::default();
        if RegQueryValueExW(
            hkey,
            w!("ProxyServer"),
            None,
            Some(&mut str_type),
            None,
            Some(&mut buf_bytes),
        )
        .is_err()
            || buf_bytes < 2
            || str_type != REG_SZ
        {
            let _ = RegCloseKey(hkey);
            return None;
        }

        let mut wide = vec![0u16; (buf_bytes as usize + 1) / 2];
        let mut read_bytes = buf_bytes;
        let ok = RegQueryValueExW(
            hkey,
            w!("ProxyServer"),
            None,
            None,
            Some(wide.as_mut_ptr() as *mut u8),
            Some(&mut read_bytes),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if !ok {
            return None;
        }

        let nul_pos = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        let raw = String::from_utf16_lossy(&wide[..nul_pos]);
        normalize_winhttp_proxy(&raw)
    }
}

const MAX_CONCURRENT_DOWNLOADS: usize = 2;

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgress {
    pub id: String,
    pub key: String,
    pub title: String,
    pub file_name: String,
    pub url: String,
    pub mirror_label: String,
    /// `"queued"` | `"downloading"` | `"applying"` | `"done"` | `"error"` | `"cancelled"`
    pub status: String,
    pub bytes_downloaded: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: f64,
    pub peak_speed_bps: f64,
    pub eta_seconds: Option<f64>,
    pub attempt: u32,
    pub max_attempts: u32,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    pub message: String,
    pub updated_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadSummary {
    pub active_count: usize,
    pub queued_count: usize,
    pub applying_count: usize,
    pub done_count: usize,
    pub error_count: usize,
    pub cancelled_count: usize,
    pub total_speed_bps: f64,
    pub total_bytes_downloaded: u64,
    pub total_bytes_expected: Option<u64>,
    pub overall_pct: Option<f64>,
    pub eta_seconds: Option<f64>,
}

struct DownloadRegistry {
    tasks: HashMap<String, DownloadProgress>,
    cancel_flags: HashMap<String, Arc<AtomicBool>>,
    active_slots: usize,
}

static DOWNLOAD_REGISTRY: OnceLock<(Mutex<DownloadRegistry>, Condvar)> = OnceLock::new();
static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(1);
static LAST_PROGRESS_PUSH_MS: AtomicU64 = AtomicU64::new(0);

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn dl_registry() -> &'static (Mutex<DownloadRegistry>, Condvar) {
    DOWNLOAD_REGISTRY.get_or_init(|| {
        (
            Mutex::new(DownloadRegistry {
                tasks: HashMap::new(),
                cancel_flags: HashMap::new(),
                active_slots: 0,
            }),
            Condvar::new(),
        )
    })
}

fn publish_progress_event(force: bool) {
    let now = now_unix_ms();
    if force {
        LAST_PROGRESS_PUSH_MS.store(now, Ordering::Relaxed);
        events::publish(BusEvent::DownloadProgress);
        return;
    }
    let prev = LAST_PROGRESS_PUSH_MS.load(Ordering::Relaxed);
    if now.saturating_sub(prev) >= 90
        && LAST_PROGRESS_PUSH_MS
            .compare_exchange(prev, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
    {
        events::publish(BusEvent::DownloadProgress);
    }
}

fn infer_mirror_label(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    if lower.contains("cdn.jsdelivr.net") {
        return "jsDelivr CDN".to_string();
    }
    if lower.starts_with("https://raw.githubusercontent.com/")
        || lower.starts_with("https://github.com/")
    {
        return "GitHub 官方源".to_string();
    }
    let m = get_mirror_config();
    match m.preset.as_str() {
        "proxy" => "GitHub 代理镜像".to_string(),
        "custom" => "自定义镜像源".to_string(),
        "jsdelivr" => "jsDelivr / 自定义源".to_string(),
        _ => "远端镜像".to_string(),
    }
}

pub fn friendly_title_for_rel(rel_path: &str) -> String {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    if clean == "manifest.json" {
        return "云端资源目录清单".to_string();
    }
    if clean.ends_with("zime_vocab_16k.json") {
        return "端侧神经模型词表 (16K)".to_string();
    }
    let file_name = clean.rsplit('/').next().unwrap_or(clean);
    let stem = file_name
        .strip_suffix(".dict.yaml")
        .or_else(|| file_name.strip_suffix(".yaml"))
        .or_else(|| file_name.strip_suffix(".yml"))
        .or_else(|| file_name.strip_suffix(".tsv"))
        .or_else(|| file_name.strip_suffix(".bin"))
        .or_else(|| file_name.strip_suffix(".znlm"))
        .or_else(|| file_name.strip_suffix(".json"))
        .or_else(|| file_name.strip_suffix(".txt"))
        .unwrap_or(file_name);

    // Match KNOWN_PACK_META by exact id or with `.dict` suffix / `zime_` prefix
    if let Some(m) = KNOWN_PACK_META.iter().find(|m| {
        m.id == stem
            || m.id == format!("{}.dict", stem)
            || m.id == format!("zime_{}", stem)
            || m.id.strip_prefix("zime_") == Some(stem)
    }) {
        return m.title.to_string();
    }
    match clean {
        "shuangpin/xiaohe.json" => "小鹤双拼方案".to_string(),
        "shuangpin/ziranma.json" => "自然码双拼方案".to_string(),
        "shuangpin/microsoft.json" => "微软双拼方案".to_string(),
        "shuangpin/sougou.json" => "搜狗双拼方案".to_string(),
        "shuangpin/abc.json" => "智能ABC 双拼方案".to_string(),
        "mappings/numbers/default_qwerty_top.json" => "顶行数字映射 (qwertyuiop)".to_string(),
        "mappings/numbers/home_row.json" => "主行数字映射 (asdfghjkl;)".to_string(),
        "mappings/symbols/default_symbols.json" => "默认 55 符号全集映射".to_string(),
        "mappings/symbols/minimal_zh.json" => "精简中文标点映射".to_string(),
        "mappings/symbols/programming.json" => "编程开发高频符号映射".to_string(),
        "mappings/symbols/baidu_symbols.json" => "百度输入法符号映射".to_string(),
        "mappings/symbols/sougou_symbols.json" => "搜狗输入法符号映射".to_string(),
        "mappings/symbols/google_symbols.json" => "谷歌输入法符号映射".to_string(),
        "layouts/mobile_qwerty.json" => "手机 26 键空间布局".to_string(),
        "layouts/qwerty_staggered.json" => "PC 错排键盘布局".to_string(),
        "layouts/t9_numpad.json" => "T9 九键小键盘布局".to_string(),
        _ => file_name.to_string(),
    }
}

fn manifest_size_hint(packs_root: &Path, rel_path: &str) -> Option<u64> {
    let manifest_path = packs_root.join("manifest.json");
    let txt = fs::read_to_string(manifest_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&txt).ok()?;
    let clean = rel_path.replace('\\', "/");
    let target = clean.trim_start_matches('/');

    fn find_in_value(v: &serde_json::Value, target: &str) -> Option<u64> {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(p) = map.get("path").and_then(|x| x.as_str()) {
                    if p.replace('\\', "/").trim_start_matches('/').eq_ignore_ascii_case(target) {
                        if let Some(sz) = map.get("size_bytes").and_then(|x| x.as_u64()) {
                            if sz > 0 {
                                return Some(sz);
                            }
                        }
                    }
                }
                for child in map.values() {
                    if let Some(found) = find_in_value(child, target) {
                        return Some(found);
                    }
                }
                None
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    if let Some(found) = find_in_value(item, target) {
                        return Some(found);
                    }
                }
                None
            }
            _ => None,
        }
    }

    find_in_value(&val, target)
}

struct DownloadSlotGuard {
    held: bool,
}

impl DownloadSlotGuard {
    fn acquire(cancel: &Arc<AtomicBool>) -> Result<Self, String> {
        let (lock, cvar) = dl_registry();
        let mut reg = lock.lock().map_err(|_| "下载队列锁异常".to_string())?;
        while reg.active_slots >= MAX_CONCURRENT_DOWNLOADS {
            if cancel.load(Ordering::Acquire) {
                return Err("下载已取消".to_string());
            }
            let (guard, _) = cvar
                .wait_timeout(reg, Duration::from_millis(120))
                .map_err(|_| "下载队列等待异常".to_string())?;
            reg = guard;
        }
        if cancel.load(Ordering::Acquire) {
            return Err("下载已取消".to_string());
        }
        reg.active_slots += 1;
        Ok(Self { held: true })
    }
}

impl Drop for DownloadSlotGuard {
    fn drop(&mut self) {
        if self.held {
            let (lock, cvar) = dl_registry();
            if let Ok(mut reg) = lock.lock() {
                reg.active_slots = reg.active_slots.saturating_sub(1);
                cvar.notify_all();
            }
        }
    }
}

fn try_enqueue_download(
    map_key: &str,
    display_key: &str,
    url: &str,
    total_hint: Option<u64>,
) -> Result<Arc<AtomicBool>, String> {
    let (lock, _) = dl_registry();
    let mut reg = lock.lock().map_err(|_| "下载状态锁异常".to_string())?;
    let now = now_unix_ms();
    if let Some(existing) = reg.tasks.get(map_key) {
        if (existing.status == "downloading" || existing.status == "queued" || existing.status == "applying")
            && now.saturating_sub(existing.updated_ms) < 180_000
        {
            return Err("该资源正在下载或排队中，请等待当前任务完成".to_string());
        }
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let file_name = display_key
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or(display_key)
        .to_string();
    let initial_status = if reg.active_slots >= MAX_CONCURRENT_DOWNLOADS {
        "queued"
    } else {
        "downloading"
    };
    let initial_msg = if initial_status == "queued" {
        "排队等待下载槽位...".to_string()
    } else {
        "正在连接服务器...".to_string()
    };
    reg.tasks.insert(
        map_key.to_string(),
        DownloadProgress {
            id: map_key.to_string(),
            key: display_key.to_string(),
            title: friendly_title_for_rel(display_key),
            file_name,
            url: url.to_string(),
            mirror_label: infer_mirror_label(url),
            status: initial_status.to_string(),
            bytes_downloaded: 0,
            total_bytes: total_hint,
            speed_bps: 0.0,
            peak_speed_bps: 0.0,
            eta_seconds: None,
            attempt: 1,
            max_attempts: 3,
            started_ms: now,
            finished_ms: None,
            message: initial_msg,
            updated_ms: now,
        },
    );
    reg.cancel_flags.insert(map_key.to_string(), cancel.clone());
    drop(reg);
    publish_progress_event(true);
    Ok(cancel)
}

fn mutate_download_progress<F>(map_key: &str, force_push: bool, f: F)
where
    F: FnOnce(&mut DownloadProgress, u64),
{
    let now = now_unix_ms();
    let (lock, _) = dl_registry();
    if let Ok(mut reg) = lock.lock() {
        if let Some(entry) = reg.tasks.get_mut(map_key) {
            f(entry, now);
            entry.updated_ms = now;
        }
    }
    publish_progress_event(force_push);
}

fn cleanup_cancel_flag(map_key: &str) {
    let (lock, _) = dl_registry();
    if let Ok(mut reg) = lock.lock() {
        reg.cancel_flags.remove(map_key);
    }
}

/// Mark a recently downloaded resource as entering the local apply/reload phase.
pub fn mark_download_applying(packs_root: &Path, rel_path: &str, message: &str) {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    let map_key = join_rel(packs_root, clean).to_string_lossy().to_ascii_lowercase();
    mutate_download_progress(&map_key, true, |p, _| {
        if p.status == "done" || p.status == "downloading" {
            p.status = "applying".to_string();
            p.speed_bps = 0.0;
            p.eta_seconds = Some(0.0);
            p.message = message.to_string();
        }
    });
}

/// Mark a resource in `"applying"` phase as fully done or failed.
pub fn finish_download_apply(packs_root: &Path, rel_path: &str, ok: bool, message: &str) {
    let norm = rel_path.replace('\\', "/");
    let clean = norm.trim_start_matches('/');
    let map_key = join_rel(packs_root, clean).to_string_lossy().to_ascii_lowercase();
    mutate_download_progress(&map_key, true, |p, now| {
        if p.status == "applying" || p.status == "downloading" {
            p.status = if ok { "done".to_string() } else { "error".to_string() };
            p.speed_bps = 0.0;
            p.eta_seconds = if ok { Some(0.0) } else { None };
            p.finished_ms = Some(now);
            p.message = message.to_string();
        }
    });
}

/// Request cancellation of a single download by its `id` or `key`.
pub fn cancel_download(id_or_key: &str) -> bool {
    let target = id_or_key.trim();
    if target.is_empty() {
        return false;
    }
    let (lock, cvar) = dl_registry();
    let Ok(mut reg) = lock.lock() else {
        return false;
    };
    let found_id = reg
        .tasks
        .iter()
        .find(|(k, v)| k.eq_ignore_ascii_case(target) || v.key.eq_ignore_ascii_case(target))
        .map(|(k, _)| k.clone());
    let Some(id) = found_id else {
        return false;
    };
    let mut cancelled = false;
    if let Some(flag) = reg.cancel_flags.get(&id) {
        flag.store(true, Ordering::Release);
        cancelled = true;
    }
    let now = now_unix_ms();
    if let Some(entry) = reg.tasks.get_mut(&id) {
        if entry.status == "queued" || entry.status == "downloading" {
            entry.status = "cancelled".to_string();
            entry.speed_bps = 0.0;
            entry.eta_seconds = None;
            entry.finished_ms = Some(now);
            entry.updated_ms = now;
            entry.message = "已手动取消".to_string();
            cancelled = true;
        }
    }
    if cancelled {
        cvar.notify_all();
    }
    drop(reg);
    if cancelled {
        publish_progress_event(true);
    }
    cancelled
}

/// Request cancellation of all active and queued downloads.
pub fn cancel_all_downloads() -> usize {
    let (lock, cvar) = dl_registry();
    let Ok(mut reg) = lock.lock() else {
        return 0;
    };
    let now = now_unix_ms();
    let mut count = 0usize;
    for flag in reg.cancel_flags.values() {
        flag.store(true, Ordering::Release);
    }
    for entry in reg.tasks.values_mut() {
        if entry.status == "queued" || entry.status == "downloading" {
            entry.status = "cancelled".to_string();
            entry.speed_bps = 0.0;
            entry.eta_seconds = None;
            entry.finished_ms = Some(now);
            entry.updated_ms = now;
            entry.message = "已手动取消".to_string();
            count += 1;
        }
    }
    if count > 0 {
        cvar.notify_all();
    }
    drop(reg);
    if count > 0 {
        publish_progress_event(true);
    }
    count
}

/// Clear all finished (`done` / `error` / `cancelled`) download records while keeping active/queued items.
pub fn clear_finished_downloads() -> usize {
    let (lock, _) = dl_registry();
    let Ok(mut reg) = lock.lock() else {
        return 0;
    };
    let before = reg.tasks.len();
    reg.tasks.retain(|_, v| {
        v.status == "downloading" || v.status == "queued" || v.status == "applying"
    });
    let removed = before.saturating_sub(reg.tasks.len());
    drop(reg);
    if removed > 0 {
        publish_progress_event(true);
    }
    removed
}

/// Remove a single finished download record from history.
pub fn remove_download_record(id_or_key: &str) -> bool {
    let target = id_or_key.trim();
    let (lock, _) = dl_registry();
    let Ok(mut reg) = lock.lock() else {
        return false;
    };
    let found_id = reg
        .tasks
        .iter()
        .find(|(k, v)| {
            (k.eq_ignore_ascii_case(target) || v.key.eq_ignore_ascii_case(target))
                && v.status != "downloading"
                && v.status != "queued"
                && v.status != "applying"
        })
        .map(|(k, _)| k.clone());
    let removed = found_id.and_then(|id| reg.tasks.remove(&id)).is_some();
    drop(reg);
    if removed {
        publish_progress_event(true);
    }
    removed
}

fn status_sort_rank(status: &str) -> u8 {
    match status {
        "downloading" => 0,
        "applying" => 1,
        "queued" => 2,
        "error" => 3,
        "done" => 4,
        "cancelled" => 5,
        _ => 6,
    }
}

/// Snapshot of active, queued, and recent download history.
pub fn current_download_progress() -> Vec<DownloadProgress> {
    let (lock, _) = dl_registry();
    let Ok(mut reg) = lock.lock() else {
        return Vec::new();
    };
    let now = now_unix_ms();
    // Retain active/queued/applying tasks and up to 2 hours of history (capped to 60 items).
    reg.tasks.retain(|_, v| {
        v.status == "downloading"
            || v.status == "queued"
            || v.status == "applying"
            || now.saturating_sub(v.updated_ms) < 7_200_000
    });
    let mut list: Vec<DownloadProgress> = reg.tasks.values().cloned().collect();
    list.sort_by(|a, b| {
        status_sort_rank(&a.status)
            .cmp(&status_sort_rank(&b.status))
            .then_with(|| b.updated_ms.cmp(&a.updated_ms))
    });
    if list.len() > 60 {
        list.truncate(60);
    }
    list
}

/// Build an aggregated summary + full list snapshot for the Settings UI floating bar and Download Center page.
pub fn download_progress_snapshot() -> serde_json::Value {
    let downloads = current_download_progress();
    let mut active_count = 0usize;
    let mut queued_count = 0usize;
    let mut applying_count = 0usize;
    let mut done_count = 0usize;
    let mut error_count = 0usize;
    let mut cancelled_count = 0usize;
    let mut total_speed_bps = 0.0f64;
    let mut total_bytes_downloaded = 0u64;
    let mut total_bytes_expected_sum = 0u64;
    let mut all_have_total = true;
    let mut in_flight_count = 0usize;

    for d in &downloads {
        match d.status.as_str() {
            "downloading" => {
                active_count += 1;
                in_flight_count += 1;
                total_speed_bps += d.speed_bps.max(0.0);
                total_bytes_downloaded = total_bytes_downloaded.saturating_add(d.bytes_downloaded);
                if let Some(tot) = d.total_bytes {
                    total_bytes_expected_sum = total_bytes_expected_sum.saturating_add(tot);
                } else {
                    all_have_total = false;
                }
            }
            "queued" => {
                queued_count += 1;
                in_flight_count += 1;
                if let Some(tot) = d.total_bytes {
                    total_bytes_expected_sum = total_bytes_expected_sum.saturating_add(tot);
                } else {
                    all_have_total = false;
                }
            }
            "applying" => {
                applying_count += 1;
                in_flight_count += 1;
                total_bytes_downloaded = total_bytes_downloaded.saturating_add(d.bytes_downloaded);
                if let Some(tot) = d.total_bytes {
                    total_bytes_expected_sum = total_bytes_expected_sum.saturating_add(tot);
                } else {
                    total_bytes_expected_sum = total_bytes_expected_sum.saturating_add(d.bytes_downloaded);
                }
            }
            "done" => done_count += 1,
            "error" => error_count += 1,
            "cancelled" => cancelled_count += 1,
            _ => {}
        }
    }

    let total_bytes_expected = if in_flight_count > 0 && all_have_total && total_bytes_expected_sum > 0 {
        Some(total_bytes_expected_sum)
    } else if in_flight_count > 0 && total_bytes_expected_sum > 0 {
        Some(total_bytes_expected_sum)
    } else {
        None
    };

    let overall_pct = total_bytes_expected.map(|tot| {
        if tot == 0 {
            100.0
        } else {
            ((total_bytes_downloaded as f64 / tot as f64) * 100.0).clamp(0.0, 100.0)
        }
    });

    let eta_seconds = if total_speed_bps > 1.0 {
        total_bytes_expected.map(|tot| {
            let rem = tot.saturating_sub(total_bytes_downloaded) as f64;
            (rem / total_speed_bps).max(0.0)
        })
    } else {
        None
    };

    let summary = DownloadSummary {
        active_count,
        queued_count,
        applying_count,
        done_count,
        error_count,
        cancelled_count,
        total_speed_bps,
        total_bytes_downloaded,
        total_bytes_expected,
        overall_pct,
        eta_seconds,
    };

    serde_json::json!({
        "downloads": downloads,
        "summary": summary,
    })
}

#[cfg(windows)]
fn http_download_once(
    url: &str,
    tmp_path: &Path,
    proxy: Option<&str>,
    map_key: &str,
    total_hint: Option<u64>,
    cancel: &Arc<AtomicBool>,
) -> Result<(u32, u64), String> {
    if cancel.load(Ordering::Acquire) {
        return Err("下载已取消".to_string());
    }
    let (secure, host, port, path_and_query) = parse_http_url(url)?;

    unsafe {
        let agent_w = wide_null("ZIME-Runtime/0.2 (WinHTTP)");
        let proxy_w = proxy.map(wide_null);
        let bypass_w = wide_null("<local>");

        let h_session = if let Some(pw) = &proxy_w {
            WinHttpOpen(
                PCWSTR(agent_w.as_ptr()),
                WINHTTP_ACCESS_TYPE_NAMED_PROXY,
                PCWSTR(pw.as_ptr()),
                PCWSTR(bypass_w.as_ptr()),
                0,
            )
        } else {
            WinHttpOpen(
                PCWSTR(agent_w.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        if h_session.is_null() {
            return Err(format!("WinHttpOpen 失败: {:?}", GetLastError()));
        }
        let session = WinHttpHandle(h_session);

        // Resolve: 15s, Connect: 15s, Send: 30s, Receive: 120s
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 120_000);

        let tls_flags: u32 =
            WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        let _ = WinHttpSetOption(
            Some(session.0),
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            Some(&tls_flags.to_ne_bytes()),
        );

        let host_w = wide_null(&host);
        let h_connect = WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0);
        if h_connect.is_null() {
            return Err(format!("WinHttpConnect({}) 失败: {:?}", host, GetLastError()));
        }
        let connect = WinHttpHandle(h_connect);

        let verb_w = wide_null("GET");
        let path_w = wide_null(&path_and_query);
        let req_flags = if secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let h_request = WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            req_flags,
        );
        if h_request.is_null() {
            return Err(format!("WinHttpOpenRequest 失败: {:?}", GetLastError()));
        }
        let request = WinHttpHandle(h_request);

        let redir_policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        let _ = WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&redir_policy.to_ne_bytes()),
        );

        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|e| format!("WinHttpSendRequest 失败: {}", e))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("WinHttpReceiveResponse 失败: {}", e))?;

        let mut status_code: u32 = 0;
        let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut header_index: u32 = 0;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut core::ffi::c_void),
            &mut status_size,
            &mut header_index,
        )
        .map_err(|e| format!("读取 HTTP 状态码失败: {}", e))?;

        if status_code != 200 {
            return Ok((status_code, 0));
        }

        // Best-effort Content-Length query, falling back to manifest size_bytes hint
        let header_len: Option<u64> = {
            let mut cl_buf = [0u16; 64];
            let mut cl_size = (cl_buf.len() * 2) as u32;
            let mut cl_idx: u32 = 0;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_CONTENT_LENGTH,
                PCWSTR::null(),
                Some(cl_buf.as_mut_ptr() as *mut core::ffi::c_void),
                &mut cl_size,
                &mut cl_idx,
            )
            .is_ok()
            {
                let chars = (cl_size as usize) / 2;
                let s = String::from_utf16_lossy(&cl_buf[..chars.min(cl_buf.len())]);
                s.trim().trim_end_matches('\0').parse::<u64>().ok().filter(|&v| v > 0)
            } else {
                None
            }
        };
        let total_expected = header_len.or(total_hint);
        mutate_download_progress(map_key, true, |p, _| {
            p.status = "downloading".to_string();
            p.url = url.to_string();
            p.mirror_label = infer_mirror_label(url);
            p.bytes_downloaded = 0;
            p.total_bytes = total_expected;
            p.speed_bps = 0.0;
            p.eta_seconds = None;
            p.message = "正在下载...".to_string();
        });

        let file = File::create(tmp_path)
            .map_err(|e| format!("创建临时下载文件 {} 失败: {}", tmp_path.display(), e))?;
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        let mut buf = vec![0u8; 64 * 1024];
        let mut total: u64 = 0;

        let started_at = Instant::now();
        let mut last_sample_at = started_at;
        let mut last_sample_bytes: u64 = 0;
        let mut ema_speed: f64 = 0.0;

        loop {
            if cancel.load(Ordering::Acquire) {
                return Err("下载已取消".to_string());
            }
            let mut bytes_read: u32 = 0;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf.len() as u32,
                &mut bytes_read,
            )
            .map_err(|e| format!("读取网络数据失败: {}", e))?;
            if bytes_read == 0 {
                break;
            }
            writer
                .write_all(&buf[..bytes_read as usize])
                .map_err(|e| format!("写入下载文件失败: {}", e))?;
            total += bytes_read as u64;

            let now_inst = Instant::now();
            let dt = now_inst.duration_since(last_sample_at).as_secs_f64();
            if dt >= 0.22 {
                let delta = total.saturating_sub(last_sample_bytes) as f64;
                let inst_speed = delta / dt;
                ema_speed = if ema_speed <= 0.0 {
                    inst_speed
                } else {
                    ema_speed * 0.65 + inst_speed * 0.35
                };
                last_sample_at = now_inst;
                last_sample_bytes = total;
            } else if ema_speed <= 0.0 {
                let elapsed = now_inst.duration_since(started_at).as_secs_f64().max(0.05);
                ema_speed = total as f64 / elapsed;
            }

            let effective_total = total_expected.map(|t| t.max(total));
            let eta = if ema_speed > 1.0 {
                effective_total.map(|tot| (tot.saturating_sub(total) as f64 / ema_speed).max(0.0))
            } else {
                None
            };
            let cur_speed = ema_speed;
            mutate_download_progress(map_key, false, |p, _| {
                p.status = "downloading".to_string();
                p.bytes_downloaded = total;
                p.total_bytes = effective_total;
                p.speed_bps = cur_speed;
                if cur_speed > p.peak_speed_bps {
                    p.peak_speed_bps = cur_speed;
                }
                p.eta_seconds = eta;
                p.message = "正在下载...".to_string();
            });
        }

        writer
            .flush()
            .map_err(|e| format!("刷新下载文件缓冲失败: {}", e))?;
        Ok((status_code, total))
    }
}

/// Progress callback invoked by a platform HTTP downloader: `(bytes_downloaded, total_bytes_opt)`.
/// Returns `false` if the download has been cancelled and should abort immediately.
pub type PlatformProgressFn<'a> = &'a mut dyn FnMut(u64, Option<u64>) -> bool;

/// Platform-provided HTTP downloader (e.g. Android `HttpURLConnection` via JNI).
/// Arguments: `(url, tmp_path, proxy_opt, progress_cb) -> Result<(status_code, bytes_downloaded), String>`.
pub type PlatformHttpDownloader = Arc<
    dyn Fn(&str, &Path, Option<&str>, PlatformProgressFn<'_>) -> Result<(u32, u64), String>
        + Send
        + Sync,
>;

static PLATFORM_HTTP_DOWNLOADER: OnceLock<PlatformHttpDownloader> = OnceLock::new();

/// Register a platform-native HTTP downloader (used on Android/iOS where WinHTTP and `curl` are unavailable).
pub fn register_platform_http_downloader(downloader: PlatformHttpDownloader) {
    let _ = PLATFORM_HTTP_DOWNLOADER.set(downloader);
}

#[cfg(not(windows))]
fn http_download_once(
    url: &str,
    tmp_path: &Path,
    proxy: Option<&str>,
    map_key: &str,
    total_hint: Option<u64>,
    cancel: &Arc<AtomicBool>,
) -> Result<(u32, u64), String> {
    if cancel.load(Ordering::Acquire) {
        return Err("下载已取消".to_string());
    }

    if let Some(downloader) = PLATFORM_HTTP_DOWNLOADER.get() {
        mutate_download_progress(map_key, true, |p, _| {
            p.status = "downloading".to_string();
            p.url = url.to_string();
            p.mirror_label = infer_mirror_label(url);
            p.total_bytes = total_hint;
            p.message = "正在下载...".to_string();
        });
        let started_at = Instant::now();
        let mut last_tick = Instant::now();
        let mut last_bytes: u64 = 0;

        let mut progress_cb = |downloaded: u64, total_opt: Option<u64>| -> bool {
            if cancel.load(Ordering::Acquire) {
                return false;
            }
            let now = Instant::now();
            let dt = now.duration_since(last_tick).as_secs_f64();
            if dt >= 0.15 {
                let delta = downloaded.saturating_sub(last_bytes);
                let speed = delta as f64 / dt.max(0.05);
                last_tick = now;
                last_bytes = downloaded;
                mutate_download_progress(map_key, false, |p, _| {
                    p.bytes_downloaded = downloaded;
                    if total_opt.is_some() {
                        p.total_bytes = total_opt;
                    }
                    p.speed_bps = speed;
                    if speed > p.peak_speed_bps {
                        p.peak_speed_bps = speed;
                    }
                    if let Some(tot) = p.total_bytes {
                        if tot > downloaded && speed > 1.0 {
                            p.eta_seconds = Some(((tot - downloaded) as f64 / speed).ceil());
                        }
                    }
                });
            }
            true
        };

        let result = downloader(url, tmp_path, proxy, &mut progress_cb);
        if cancel.load(Ordering::Acquire) {
            let _ = fs::remove_file(tmp_path);
            return Err("下载已取消".to_string());
        }
        let (status_code, total) = result?;
        let elapsed = started_at.elapsed().as_secs_f64().max(0.05);
        let avg_speed = total as f64 / elapsed;
        mutate_download_progress(map_key, false, |p, _| {
            p.bytes_downloaded = total;
            p.total_bytes = Some(total);
            p.speed_bps = avg_speed;
            if avg_speed > p.peak_speed_bps {
                p.peak_speed_bps = avg_speed;
            }
        });
        return Ok((status_code, total));
    }

    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-fsSL", "--connect-timeout", "15", "--max-time", "120", "-o"])
        .arg(tmp_path)
        .arg(url);
    if let Some(p) = proxy {
        cmd.args(["-x", p]);
    }
    mutate_download_progress(map_key, true, |p, _| {
        p.status = "downloading".to_string();
        p.url = url.to_string();
        p.mirror_label = infer_mirror_label(url);
        p.total_bytes = total_hint;
        p.message = "正在下载...".to_string();
    });
    let started_at = Instant::now();
    let status = cmd
        .status()
        .map_err(|e| format!("调用 curl 下载失败: {}", e))?;
    if cancel.load(Ordering::Acquire) {
        let _ = fs::remove_file(tmp_path);
        return Err("下载已取消".to_string());
    }
    if !status.success() {
        return Err(format!("curl 下载失败 (exit={:?})", status.code()));
    }
    let total = fs::metadata(tmp_path).map(|m| m.len()).unwrap_or(0);
    let elapsed = started_at.elapsed().as_secs_f64().max(0.05);
    let avg_speed = total as f64 / elapsed;
    mutate_download_progress(map_key, false, |p, _| {
        p.bytes_downloaded = total;
        p.total_bytes = Some(total);
        p.speed_bps = avg_speed;
        if avg_speed > p.peak_speed_bps {
            p.peak_speed_bps = avg_speed;
        }
    });
    Ok((200, total))
}

/// Download a file from `url` to `dst` atomically via native Windows WinHTTP (pure Rust, zero external commands).
#[allow(dead_code)]
pub fn download_url_to_file(url: &str, dst: &Path) -> Result<(), String> {
    let progress_key = dst
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();
    download_url_to_file_with_key(url, dst, &progress_key)
}

pub fn download_url_to_file_with_key(
    url: &str,
    dst: &Path,
    progress_key: &str,
) -> Result<(), String> {
    download_urls_to_file_with_hint(&[url.to_string()], dst, progress_key, None)
}

fn download_urls_to_file_with_hint(
    urls: &[String],
    dst: &Path,
    progress_key: &str,
    total_hint: Option<u64>,
) -> Result<(), String> {
    let first_url = urls.first().map(|s| s.as_str()).unwrap_or("");
    let map_key = dst.to_string_lossy().to_ascii_lowercase();
    let cancel = try_enqueue_download(&map_key, progress_key, first_url, total_hint)?;

    let slot_guard = match DownloadSlotGuard::acquire(&cancel) {
        Ok(g) => g,
        Err(e) => {
            mutate_download_progress(&map_key, true, |p, now| {
                p.status = "cancelled".to_string();
                p.speed_bps = 0.0;
                p.eta_seconds = None;
                p.finished_ms = Some(now);
                p.message = e.clone();
            });
            cleanup_cancel_flag(&map_key);
            return Err(e);
        }
    };

    let result = (|| -> Result<(), String> {
        if let Some(parent) = dst.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                let msg = format!("无法创建目录 {}: {}", parent.display(), e);
                mutate_download_progress(&map_key, true, |p, now| {
                    p.status = "error".to_string();
                    p.speed_bps = 0.0;
                    p.eta_seconds = None;
                    p.finished_ms = Some(now);
                    p.message = msg.clone();
                });
                return Err(msg);
            }
        }
        let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = dst.with_extension(format!(
            "{}.downloading.{}.{}",
            dst.extension().and_then(|e| e.to_str()).unwrap_or("tmp"),
            std::process::id(),
            seq
        ));
        let _ = fs::remove_file(&tmp);

        let sys_proxy = detect_winhttp_proxy();
        let mut last_err = String::new();

        for (url_idx, url) in urls.iter().enumerate() {
            if cancel.load(Ordering::Acquire) {
                let _ = fs::remove_file(&tmp);
                mutate_download_progress(&map_key, true, |p, now| {
                    p.status = "cancelled".to_string();
                    p.speed_bps = 0.0;
                    p.eta_seconds = None;
                    p.finished_ms = Some(now);
                    p.message = "已手动取消".to_string();
                });
                return Err("下载已取消".to_string());
            }

            if url_idx > 0 {
                log_line(
                    "PACKS",
                    &format!("mirror {} failed ({}), falling back to {}", urls[url_idx - 1], last_err, url),
                );
                mutate_download_progress(&map_key, true, |p, _| {
                    p.status = "downloading".to_string();
                    p.url = url.to_string();
                    p.mirror_label = infer_mirror_label(url);
                    p.bytes_downloaded = 0;
                    p.speed_bps = 0.0;
                    p.eta_seconds = None;
                    p.attempt = 1;
                    p.message = format!("主源失败，自动回退 {}...", infer_mirror_label(url));
                });
            }

            log_line(
                "PACKS",
                &format!(
                    "WinHTTP downloading {} -> {}{}",
                    url,
                    dst.display(),
                    sys_proxy
                        .as_deref()
                        .map(|p| format!(" (proxy={})", p))
                        .unwrap_or_default()
                ),
            );

            for attempt in 1..=3 {
                if cancel.load(Ordering::Acquire) {
                    let _ = fs::remove_file(&tmp);
                    mutate_download_progress(&map_key, true, |p, now| {
                        p.status = "cancelled".to_string();
                        p.speed_bps = 0.0;
                        p.eta_seconds = None;
                        p.finished_ms = Some(now);
                        p.message = "已手动取消".to_string();
                    });
                    return Err("下载已取消".to_string());
                }
                let _ = fs::remove_file(&tmp);
                mutate_download_progress(&map_key, attempt > 1, |p, _| {
                    p.status = "downloading".to_string();
                    p.url = url.to_string();
                    p.mirror_label = infer_mirror_label(url);
                    p.attempt = attempt;
                    if attempt > 1 {
                        p.bytes_downloaded = 0;
                        p.speed_bps = 0.0;
                        p.eta_seconds = None;
                        p.message = format!("连接中断，正在第 {} 次重试...", attempt);
                    }
                });

                match http_download_once(
                    url,
                    &tmp,
                    sys_proxy.as_deref(),
                    &map_key,
                    total_hint,
                    &cancel,
                ) {
                    Ok((200, total)) if total > 0 => {
                        if dst.exists() {
                            let _ = fs::remove_file(dst);
                        }
                        if let Err(e) = fs::rename(&tmp, dst) {
                            let msg = format!("保存下载文件到 {} 失败: {}", dst.display(), e);
                            mutate_download_progress(&map_key, true, |p, now| {
                                p.status = "error".to_string();
                                p.bytes_downloaded = total;
                                p.total_bytes = Some(total);
                                p.speed_bps = 0.0;
                                p.eta_seconds = None;
                                p.finished_ms = Some(now);
                                p.message = msg.clone();
                            });
                            return Err(msg);
                        }
                        log_line(
                            "PACKS",
                            &format!("Saved {} ({} bytes)", dst.display(), total),
                        );
                        mutate_download_progress(&map_key, true, |p, now| {
                            let elapsed = now.saturating_sub(p.started_ms).max(50) as f64 / 1000.0;
                            let avg_speed = total as f64 / elapsed;
                            p.status = "done".to_string();
                            p.bytes_downloaded = total;
                            p.total_bytes = Some(total);
                            p.speed_bps = avg_speed;
                            if avg_speed > p.peak_speed_bps {
                                p.peak_speed_bps = avg_speed;
                            }
                            p.eta_seconds = Some(0.0);
                            p.finished_ms = Some(now);
                            p.message = "下载完成".to_string();
                        });
                        return Ok(());
                    }
                    Ok((200, _)) => {
                        let _ = fs::remove_file(&tmp);
                        last_err = format!("下载的文件为空: {}", url);
                    }
                    Ok((code, _)) => {
                        let _ = fs::remove_file(&tmp);
                        // Do not retry 4xx client errors on the same URL
                        if (400..500).contains(&code) {
                            last_err = format!("HTTP {} ({})", code, url);
                            break;
                        }
                        last_err = format!("HTTP {}", code);
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&tmp);
                        if cancel.load(Ordering::Acquire) {
                            mutate_download_progress(&map_key, true, |p, now| {
                                p.status = "cancelled".to_string();
                                p.speed_bps = 0.0;
                                p.eta_seconds = None;
                                p.finished_ms = Some(now);
                                p.message = "已手动取消".to_string();
                            });
                            return Err("下载已取消".to_string());
                        }
                        last_err = e;
                    }
                }
                if attempt < 3 {
                    thread::sleep(Duration::from_millis(500 * attempt as u64));
                }
            }
        }

        let msg = format!("下载失败: {}", last_err);
        mutate_download_progress(&map_key, true, |p, now| {
            p.status = "error".to_string();
            p.speed_bps = 0.0;
            p.eta_seconds = None;
            p.finished_ms = Some(now);
            p.message = msg.clone();
        });
        Err(msg)
    })();

    drop(slot_guard);
    cleanup_cancel_flag(&map_key);
    result
}

/// Download a relative path from the configured mirror (with optional GitHub fallback) into `packs_root/<rel_path>`.
/// Only called on explicit user action; NEVER called automatically on startup.
pub fn ensure_remote_file(
    packs_root: &Path,
    rel_path: &str,
    force: bool,
) -> Result<PathBuf, String> {
    let norm_rel = rel_path.replace('\\', "/");
    let clean_rel = norm_rel.trim_start_matches('/');
    let local_path = join_rel(packs_root, clean_rel);
    if !force {
        if let Ok(m) = fs::metadata(&local_path) {
            if m.len() > 0 {
                return Ok(local_path);
            }
        }
    }
    let urls = candidate_urls_for_asset(packs_root, clean_rel);
    let size_hint = manifest_size_hint(packs_root, clean_rel);
    download_urls_to_file_with_hint(&urls, &local_path, clean_rel, size_hint)?;
    Ok(local_path)
}

/// Delete a locally downloaded file under `packs_root/<rel_path>`.
pub fn delete_local_file(packs_root: &Path, rel_path: &str) -> Result<bool, String> {
    let norm_rel = rel_path.replace('\\', "/");
    let clean_rel = norm_rel.trim_start_matches('/');
    let local_path = join_rel(packs_root, clean_rel);
    if local_path.exists() {
        fs::remove_file(&local_path)
            .map_err(|e| format!("删除本地文件 {} 失败: {}", local_path.display(), e))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Extract the repo-relative path if `path` is either relative (`dicts/domains/...`) or inside `packs_root`
/// (or a legacy sibling `zime-packs/` path).
pub fn extract_repo_rel_path(path: &str, packs_root: &Path) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let pb = Path::new(trimmed);
    if !pb.is_absolute() {
        let norm = trimmed.replace('\\', "/");
        if norm.starts_with("dicts/")
            || norm.starts_with("ngram/")
            || norm.starts_with("models/")
            || norm.starts_with("vocab/")
            || norm.starts_with("shuangpin/")
            || norm.starts_with("mappings/")
            || norm.starts_with("layouts/")
            || norm.starts_with("configs/")
            || norm == "manifest.json"
        {
            return Some(norm);
        }
        return None;
    }

    if let Ok(rel) = pb.strip_prefix(packs_root) {
        return Some(rel.to_string_lossy().replace('\\', "/"));
    }

    let norm = trimmed.replace('\\', "/");
    let norm_lower = norm.to_ascii_lowercase();
    let root_norm = packs_root.to_string_lossy().replace('\\', "/");
    let root_prefix = format!("{}/", root_norm.trim_end_matches('/').to_ascii_lowercase());
    if norm_lower.starts_with(&root_prefix) {
        return Some(norm[root_prefix.len()..].to_string());
    }
    if let Some(pos) = norm_lower.find("/zime-packs/") {
        return Some(norm[pos + "/zime-packs/".len()..].to_string());
    }
    if !pb.exists() {
        if let Some(pos) = norm_lower.find("/packs/") {
            let tail = &norm[pos + "/packs/".len()..];
            if tail.starts_with("dicts/")
                || tail.starts_with("ngram/")
                || tail.starts_with("shuangpin/")
                || tail.starts_with("mappings/")
                || tail.starts_with("layouts/")
                || tail.starts_with("configs/")
            {
                return Some(tail.to_string());
            }
        }
    }
    None
}

/// Pull ONLY `manifest.json` from GitHub when the user clicks "拉取 GitHub 资源清单".
/// Does NOT auto-download any dicts, n-grams, shuangpin schemes, layouts, or mappings.
pub fn sync_manifest_only(packs_root: &Path, force: bool) -> Result<serde_json::Value, String> {
    ensure_remote_file(packs_root, "manifest.json", force)?;
    Ok(load_manifest_catalog(packs_root))
}

/// Ensure a specific dictionary pack file is downloaded locally (when it references a `zime-packs` path)
/// and return its resolved local absolute path. Only invoked on explicit user click.
/// If the user provides an existing local absolute path, it is ALWAYS used directly as-is.
pub fn ensure_pack_file_local(
    packs_root: &Path,
    path_input: &str,
    force_remote: bool,
) -> Result<PathBuf, String> {
    let trimmed = path_input.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    let pb = PathBuf::from(trimmed);
    if !force_remote && pb.is_absolute() && pb.exists() {
        return Ok(clean_path(fs::canonicalize(&pb).unwrap_or(pb)));
    }
    if let Some(rel) = extract_repo_rel_path(trimmed, packs_root) {
        return ensure_remote_file(packs_root, &rel, force_remote);
    }
    if pb.exists() {
        Ok(clean_path(fs::canonicalize(&pb).unwrap_or(pb)))
    } else {
        Err(format!("找不到本地词典包文件: {}", trimmed))
    }
}

/// Normalize resource paths in `EngineConfig` so repo-relative or legacy paths resolve under
/// `packs_root` (`<app_root>/packs/...`).
/// IMPORTANT:
/// - Existing local absolute paths (e.g. `D:\dicts\my.tsv` or `C:\zime-packs\ngram\zh_trigram.bin`)
///   are ALWAYS preserved untouched!
/// - Empty `user_model.profile_path` (`""`) is preserved for zime-core's ephemeral in-memory mode!
/// - Does NOT perform any network downloads.
pub fn normalize_config_paths_for_packs(
    cfg: &mut EngineConfig,
    packs_root: &Path,
    app_root: &Path,
) -> bool {
    let mut changed = false;

    let to_local_pack_path = |raw: &str| -> Option<String> {
        let stripped = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if stripped.is_empty() {
            return None;
        }
        let pb = Path::new(stripped);
        // Never hijack a real existing local absolute file path chosen by the user!
        if pb.is_absolute() && pb.exists() {
            let cleaned = clean_path(pb.to_path_buf()).to_string_lossy().to_string();
            return if cleaned != raw { Some(cleaned) } else { None };
        }
        let norm = stripped.replace('\\', "/");
        let mapped_rel: Option<String> = match norm.as_str() {
            "data/rime_ice_zh.tsv" => Some("dicts/base/rime_ice_zh.tsv".to_string()),
            "data/zh_lexicon.tsv" => Some("dicts/base/zh_lexicon.tsv".to_string()),
            "data/en_lexicon.tsv" => Some("dicts/base/en_lexicon.tsv".to_string()),
            "data/en_common_ext.tsv" => Some("dicts/base/en_common_ext.tsv".to_string()),
            "data/zh_trigram.bin" => Some("ngram/zh_trigram.bin".to_string()),
            "data/zh_char_trigram.bin" => Some("ngram/zh_char_trigram.bin".to_string()),
            "data/corpus.txt" => Some("ngram/corpus.txt".to_string()),
            _ => extract_repo_rel_path(&norm, packs_root),
        };
        if let Some(rel) = mapped_rel {
            Some(join_rel(packs_root, &rel).to_string_lossy().to_string())
        } else if stripped != raw {
            Some(stripped.to_string())
        } else {
            None
        }
    };

    for p in &mut cfg.zh_dicts {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }
    for p in &mut cfg.en_dicts {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }
    if let Some(p) = &mut cfg.lm_bin {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }
    if let Some(p) = &mut cfg.char_lm_bin {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }
    if let Some(p) = &mut cfg.corpus_path {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }
    for entry in &mut cfg.dict_packs.packs {
        if let Some(new_p) = to_local_pack_path(&entry.path) {
            if entry.path != new_p {
                entry.path = new_p;
                changed = true;
            }
        }
    }
    for p in &mut cfg.emoji.dict_paths {
        if let Some(new_p) = to_local_pack_path(p) {
            if *p != new_p {
                *p = new_p;
                changed = true;
            }
        }
    }

    // Preserve empty profile_path (`""`) so zime-core ephemeral in-memory profile mode works!
    // Only remap legacy relative/sibling profile paths to `<app_root>/data/user_profile.json`.
    let norm_prof = cfg.user_model.profile_path.trim().replace('\\', "/");
    if !norm_prof.is_empty()
        && (norm_prof == "data/user_profile.json"
            || norm_prof.to_ascii_lowercase().contains("zime-core/")
            || norm_prof.to_ascii_lowercase().contains("/zime-packs/"))
    {
        let local_prof = app_root.join("data").join("user_profile.json");
        let target = local_prof.to_string_lossy().to_string();
        if cfg.user_model.profile_path != target {
            cfg.user_model.profile_path = target;
            changed = true;
        }
    }

    // If a shuangpin scheme name is configured and has been downloaded locally, attach its JSON definition
    // (never silently fall back to hardcoded built-in schemes).
    if cfg.custom_shuangpin.is_none() && !cfg.shuangpin_scheme.trim().is_empty() {
        if let Some(scheme) = load_shuangpin_pack(packs_root, &cfg.shuangpin_scheme) {
            cfg.custom_shuangpin = Some(scheme);
            changed = true;
        }
    }

    changed
}

/// Load a specific shuangpin scheme JSON ONLY from locally downloaded `<packs_root>/shuangpin/`.
pub fn load_shuangpin_pack(packs_root: &Path, id: &str) -> Option<ShuangpinScheme> {
    let sp_dir = packs_root.join("shuangpin");
    let direct = sp_dir.join(format!("{}.json", id));
    if direct.exists() {
        if let Ok(txt) = fs::read_to_string(&direct) {
            if let Ok(scheme) = serde_json::from_str::<ShuangpinScheme>(&txt) {
                return Some(scheme);
            }
        }
    }
    if let Ok(entries) = fs::read_dir(&sp_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(scheme) = serde_json::from_str::<ShuangpinScheme>(&txt) {
                        if scheme.name.eq_ignore_ascii_case(id) {
                            return Some(scheme);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Load a specific keyboard layout JSON + optional `key_groups` (e.g. T9 numpad)
/// ONLY from locally downloaded `<packs_root>/layouts/`.
pub fn load_layout_pack_with_groups(
    packs_root: &Path,
    name: &str,
) -> Option<(KeyboardLayout, HashMap<char, Vec<char>>)> {
    let dir = packs_root.join("layouts");
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(layout) = serde_json::from_str::<KeyboardLayout>(&txt) {
                        if layout.name.eq_ignore_ascii_case(name) {
                            let raw_val: serde_json::Value =
                                serde_json::from_str(&txt).unwrap_or_default();
                            let key_groups: HashMap<char, Vec<char>> = raw_val
                                .get("key_groups")
                                .and_then(|v| serde_json::from_value(v.clone()).ok())
                                .unwrap_or_default();
                            return Some((layout, key_groups));
                        }
                    }
                }
            }
        }
    }
    None
}

/// Load a specific keyboard layout JSON ONLY from locally downloaded `<packs_root>/layouts/`.
#[allow(dead_code)]
pub fn load_layout_pack(packs_root: &Path, name: &str) -> Option<KeyboardLayout> {
    load_layout_pack_with_groups(packs_root, name).map(|(l, _)| l)
}

pub fn load_number_map_pack_file(path: &Path) -> Result<NumberMapPack, String> {
    let txt = fs::read_to_string(path)
        .map_err(|e| format!("读取数字映射文件 {} 失败: {}", path.display(), e))?;
    serde_json::from_str::<NumberMapPack>(&txt)
        .map_err(|e| format!("解析数字映射 JSON 失败: {}", e))
}

pub fn load_symbol_map_pack_file(path: &Path) -> Result<SymbolMapPack, String> {
    let txt = fs::read_to_string(path)
        .map_err(|e| format!("读取符号映射文件 {} 失败: {}", path.display(), e))?;
    serde_json::from_str::<SymbolMapPack>(&txt)
        .map_err(|e| format!("解析符号映射 JSON 失败: {}", e))
}

/// Load ONLY the presets that have actually been downloaded by the user into `<packs_root>/`.
/// Contains ZERO hardcoded built-in schemes or layouts!
pub fn load_all_presets(packs_root: &Path) -> serde_json::Value {
    let mut shuangpin: BTreeMap<String, ShuangpinScheme> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(packs_root.join("shuangpin")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(scheme) = serde_json::from_str::<ShuangpinScheme>(&txt) {
                        shuangpin.insert(scheme.name.clone(), scheme);
                    }
                }
            }
        }
    }

    let mut layouts: BTreeMap<String, KeyboardLayout> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(packs_root.join("layouts")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(layout) = serde_json::from_str::<KeyboardLayout>(&txt) {
                        layouts.insert(layout.name.clone(), layout);
                    }
                }
            }
        }
    }

    let mut number_maps: BTreeMap<String, NumberMapPack> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(packs_root.join("mappings").join("numbers")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(pack) = serde_json::from_str::<NumberMapPack>(&txt) {
                        number_maps.insert(pack.name.clone(), pack);
                    }
                }
            }
        }
    }

    let mut symbol_maps: BTreeMap<String, SymbolMapPack> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(packs_root.join("mappings").join("symbols")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(txt) = fs::read_to_string(&p) {
                    if let Ok(pack) = serde_json::from_str::<SymbolMapPack>(&txt) {
                        symbol_maps.insert(pack.name.clone(), pack);
                    }
                }
            }
        }
    }

    serde_json::json!({
        "shuangpin": shuangpin,
        "layouts": layouts,
        "number_maps": number_maps,
        "symbol_maps": symbol_maps,
    })
}

/// Extract fallback description comment + up to `limit` sample words from an already-downloaded dict file.
fn extract_local_dict_preview(path: &Path, limit: usize) -> (Option<String>, Vec<String>) {
    let Ok(content) = fs::read_to_string(path) else {
        return (None, Vec::new());
    };
    let mut desc: Option<String> = None;
    let mut samples: Vec<String> = Vec::new();
    let mut in_yaml = false;
    for (idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        if idx == 0 && line == "---" {
            in_yaml = true;
            continue;
        }
        if line.starts_with('#') {
            if desc.is_none() {
                let c = line.trim_start_matches('#').trim();
                if !c.is_empty() && !c.starts_with("===") {
                    desc = Some(c.to_string());
                }
            }
            continue;
        }
        if in_yaml {
            if line == "..." {
                in_yaml = false;
            }
            continue;
        }
        if let Some(word) = line
            .split('\t')
            .next()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            if !samples.iter().any(|w| w == word) {
                samples.push(word.to_string());
                if samples.len() >= limit {
                    break;
                }
            }
        }
    }
    (desc, samples)
}

/// Minimal zero-dependency FIPS 180-4 SHA-256 hasher for cloud update detection.
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bytes: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bytes: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let blk = self.buf;
                Self::compress(&mut self.state, &blk);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let blk: [u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.state, &blk);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let total_bits = self.total_bytes.wrapping_mul(8);
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let zeros = [0u8; 64];
            let pad = 64 - self.buf_len;
            self.update(&zeros[..pad]);
        }
        let zeros = [0u8; 56];
        let pad = 56 - self.buf_len;
        if pad > 0 {
            self.update(&zeros[..pad]);
        }
        let len_bytes = total_bits.to_be_bytes();
        self.buf[56..64].copy_from_slice(&len_bytes);
        let blk = self.buf;
        Self::compress(&mut self.state, &blk);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write as _;
            let _ = write!(&mut hex, "{:08x}", word);
        }
        hex
    }
}

fn is_text_hash_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "json" | "yaml" | "yml" | "tsv" | "txt"
            )
        })
        .unwrap_or(false)
}

/// Compute (and memoize by path + mtime + file size) the canonical SHA-256 hex digest of a local pack file.
/// Text files normalize `\r\n` -> `\n` to match `zime-packs/scripts/validate_and_index.py` across OSes.
fn local_canonical_sha256(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let size = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, u128, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some((c_sz, c_mt, c_hex)) = map.get(path) {
            if *c_sz == size && *c_mt == mtime_ns {
                return Some(c_hex.clone());
            }
        }
    }

    let mut hasher = Sha256::new();
    if is_text_hash_path(path) {
        let raw = fs::read(path).ok()?;
        // Stream-skip '\r' before '\n' without extra allocation when already LF
        let mut start = 0usize;
        for i in 0..raw.len() {
            if raw[i] == b'\r' && i + 1 < raw.len() && raw[i + 1] == b'\n' {
                if i > start {
                    hasher.update(&raw[start..i]);
                }
                start = i + 1;
            }
        }
        if start < raw.len() {
            hasher.update(&raw[start..]);
        }
    } else {
        let mut f = File::open(path).ok()?;
        let mut buf = vec![0u8; 1 << 18];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    let hex = hasher.finish_hex();
    if let Ok(mut map) = cache.lock() {
        map.insert(path.to_path_buf(), (size, mtime_ns, hex.clone()));
    }
    Some(hex)
}

fn enrich_resource_entry(item: &mut serde_json::Value, packs_root: &Path, is_dict: bool) -> bool {
    let Some(obj) = item.as_object_mut() else {
        return false;
    };
    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let rel_path = obj
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace('\\', "/");

    let local_path = join_rel(packs_root, &rel_path);
    let local_size = fs::metadata(&local_path).map(|m| m.len()).unwrap_or(0);
    let downloaded = local_size > 0;
    let is_release = obj
        .get("distribution")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("release"))
        .unwrap_or(false)
        || is_release_asset(packs_root, &rel_path);
    let remote_url = if is_release {
        release_url_for_rel(&rel_path)
    } else {
        remote_url_for_rel(&rel_path)
    };

    // Detect cloud update strictly by comparing remote manifest sha256 (or size_bytes fallback)
    // against the local downloaded file.
    let remote_sha256 = obj
        .get("sha256")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| s.len() == 64);
    let remote_size = obj.get("size_bytes").and_then(|v| v.as_u64());
    let has_update = if downloaded {
        if let Some(ref rsha) = remote_sha256 {
            local_canonical_sha256(&local_path)
                .map(|lsha| lsha != *rsha)
                .unwrap_or(false)
        } else if let Some(rsz) = remote_size {
            rsz > 0 && local_size != rsz
        } else {
            false
        }
    } else {
        false
    };

    let known = KNOWN_PACK_META.iter().find(|m| m.id == id);

    let (local_desc, local_samples) = if is_dict
        && downloaded
        && (known.is_none()
            || !obj.contains_key("description")
            || !obj.contains_key("sample_words"))
    {
        extract_local_dict_preview(&local_path, 6)
    } else {
        (None, Vec::new())
    };

    let has_manifest_title = obj
        .get("title")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty());
    if !has_manifest_title {
        let title = known.map(|m| m.title).unwrap_or(id.as_str());
        obj.insert("title".to_string(), serde_json::json!(title));
    }
    let has_manifest_desc = obj
        .get("description")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty());
    // Always respect remote manifest.json descriptions when present (so new model versions like
    // v4.3 / v4.4 update UI labels automatically from GitHub without rebuilding the client).
    // Only fall back to KNOWN_PACK_META when manifest omits description or (for legacy release
    // entries that had English-only notes) has no CJK characters.
    let desc_has_cjk = obj
        .get("description")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)));
    if let Some(m) = known {
        if !has_manifest_desc || (is_release && !desc_has_cjk) {
            obj.insert("description".to_string(), serde_json::json!(m.description));
        }
    } else if !has_manifest_desc {
        let desc = local_desc
            .unwrap_or_else(|| format!("来自 GitHub zime-packs ({})", rel_path));
        obj.insert("description".to_string(), serde_json::json!(desc));
    }
    if !obj.contains_key("size_bytes") && downloaded {
        obj.insert("size_bytes".to_string(), serde_json::json!(local_size));
    }
    if is_dict && !obj.contains_key("sample_words") {
        let samples: Vec<String> = if let Some(m) = known {
            m.samples.iter().map(|s| s.to_string()).collect()
        } else {
            local_samples
        };
        obj.insert("sample_words".to_string(), serde_json::json!(samples));
    }

    if is_release {
        obj.insert("distribution".to_string(), serde_json::json!("release"));
    }
    obj.insert(
        "local_path".to_string(),
        serde_json::json!(local_path.to_string_lossy().to_string()),
    );
    obj.insert("local_size_bytes".to_string(), serde_json::json!(local_size));
    obj.insert("downloaded".to_string(), serde_json::json!(downloaded));
    obj.insert("has_update".to_string(), serde_json::json!(has_update));
    obj.insert("remote_url".to_string(), serde_json::json!(remote_url));
    has_update
}

/// Load downloaded `manifest.json` (if present locally) and enrich ALL sections
/// (configs, shuangpin, mappings, layouts, ngram, release_assets, dicts.base/domains/games/demos)
/// with local download status, cloud update status (`has_update`), local path, GitHub URL, titles, descriptions, and samples.
pub fn load_manifest_catalog(packs_root: &Path) -> serde_json::Value {
    let manifest_path = packs_root.join("manifest.json");
    let manifest_exists = manifest_path.exists();
    let mut val: serde_json::Value = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|txt| serde_json::from_str(&txt).ok())
        .unwrap_or_else(|| {
            serde_json::json!({
                "repository": "zime-packs",
                "configs": [],
                "shuangpin": [],
                "mappings": { "numbers": [], "symbols": [] },
                "layouts": [],
                "ngram": [],
                "release_assets": [],
                "dicts": {
                    "base": [],
                    "demos": [],
                    "domains": [],
                    "games": { "genres": [], "titles": [] }
                }
            })
        });

    let mut updates_available = 0usize;

    if let Some(arr) = val.get_mut("release_assets").and_then(|v| v.as_array_mut()) {
        // Filter out obsolete cloud `lexicon.zlex` entries from any older cached manifest.json
        arr.retain(|item| {
            let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let p = item.get("path").and_then(|v| v.as_str()).unwrap_or("");
            id != "lexicon_zlex" && !p.to_ascii_lowercase().ends_with(".zlex")
        });
    }

    let mut counted_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Enrich `configs` for metadata without inflating `updates_available` (configs are not shown as cards in UI).
    if let Some(arr) = val.get_mut("configs").and_then(|v| v.as_array_mut()) {
        for item in arr.iter_mut() {
            let _ = enrich_resource_entry(item, packs_root, false);
        }
    }
    for top_arr in ["shuangpin", "layouts", "release_assets", "ngram"] {
        if let Some(arr) = val.get_mut(top_arr).and_then(|v| v.as_array_mut()) {
            for item in arr.iter_mut() {
                if enrich_resource_entry(item, packs_root, false) {
                    let dedup_key = format!(
                        "{}:{}",
                        if top_arr == "ngram" || top_arr == "release_assets" {
                            "ngram"
                        } else {
                            top_arr
                        },
                        item.get("id")
                            .and_then(|v| v.as_str())
                            .or_else(|| item.get("path").and_then(|v| v.as_str()))
                            .unwrap_or("")
                    );
                    if counted_ids.insert(dedup_key) {
                        updates_available += 1;
                    }
                }
            }
        }
    }

    if let Some(mappings) = val.get_mut("mappings").and_then(|m| m.as_object_mut()) {
        for group in ["numbers", "symbols", "emoji"] {
            if let Some(arr) = mappings.get_mut(group).and_then(|v| v.as_array_mut()) {
                for item in arr.iter_mut() {
                    if enrich_resource_entry(item, packs_root, false) {
                        updates_available += 1;
                    }
                }
            }
        }
    }

    if let Some(dicts) = val.get_mut("dicts").and_then(|d| d.as_object_mut()) {
        for group in ["base", "domains", "demos"] {
            if let Some(arr) = dicts.get_mut(group).and_then(|v| v.as_array_mut()) {
                for item in arr.iter_mut() {
                    if enrich_resource_entry(item, packs_root, true) {
                        updates_available += 1;
                    }
                }
            }
        }
        if let Some(games) = dicts.get_mut("games").and_then(|g| g.as_object_mut()) {
            for group in ["genres", "titles"] {
                if let Some(arr) = games.get_mut(group).and_then(|v| v.as_array_mut()) {
                    for item in arr.iter_mut() {
                        if enrich_resource_entry(item, packs_root, true) {
                            updates_available += 1;
                        }
                    }
                }
            }
        }
    }

    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "manifest_exists".to_string(),
            serde_json::json!(manifest_exists),
        );
        obj.insert(
            "updates_available".to_string(),
            serde_json::json!(updates_available),
        );
        obj.insert("repo_url".to_string(), serde_json::json!(repo_url()));
        obj.insert(
            "raw_base_url".to_string(),
            serde_json::json!(raw_base_url()),
        );
        obj.insert(
            "release_base_url".to_string(),
            serde_json::json!(release_base_url()),
        );
        obj.insert(
            "local_packs_root".to_string(),
            serde_json::json!(packs_root.to_string_lossy().to_string()),
        );
        obj.insert(
            "mirror".to_string(),
            serde_json::to_value(get_mirror_config()).unwrap_or(serde_json::Value::Null),
        );
        obj.insert("mirror_presets".to_string(), mirror_presets_json());
    }

    val
}

/// Download a dictionary pack (and optionally its `extends` genre parents from local `manifest.json`)
/// WITHOUT holding any engine lock, so typing & system input remain 100% responsive during downloads.
pub fn predownload_pack_and_extends(
    packs_root: &Path,
    id: &str,
    path: &str,
    include_extends: bool,
) -> Result<(), String> {
    if include_extends {
        let catalog = load_manifest_catalog(packs_root);
        let mut dep_paths: Vec<String> = Vec::new();
        let mut collect_extends = |arr_opt: Option<&Vec<serde_json::Value>>| {
            if let Some(arr) = arr_opt {
                if let Some(entry) = arr.iter().find(|it| {
                    it.get("id").and_then(|v| v.as_str()) == Some(id)
                        || it.get("path").and_then(|v| v.as_str()) == Some(path)
                }) {
                    if let Some(exts) = entry.get("extends").and_then(|v| v.as_array()) {
                        for ext in exts.iter().filter_map(|v| v.as_str()) {
                            dep_paths.push(format!("dicts/games/{}.dict.yaml", ext.trim_start_matches('/')));
                        }
                    }
                }
            }
        };
        collect_extends(
            catalog
                .get("dicts")
                .and_then(|d| d.get("games"))
                .and_then(|g| g.get("titles"))
                .and_then(|v| v.as_array()),
        );
        collect_extends(
            catalog
                .get("dicts")
                .and_then(|d| d.get("games"))
                .and_then(|g| g.get("genres"))
                .and_then(|v| v.as_array()),
        );
        for dep_rel in dep_paths {
            let _ = ensure_pack_file_local(packs_root, &dep_rel, false)?;
        }
    }
    let _ = ensure_pack_file_local(packs_root, path, false)?;
    Ok(())
}

/// Fetch the `skins` array from remote `zime-packs/manifest.json` (GitHub raw).
pub fn fetch_cloud_skins_manifest() -> Result<Vec<serde_json::Value>, String> {
    let tmp = std::env::temp_dir().join("zime_cloud_manifest_skins.json");
    let url = format!("{}/manifest.json", DEFAULT_RAW_BASE_URL);
    download_url_to_file(&url, &tmp)?;
    let text = fs::read_to_string(&tmp).map_err(|e| format!("读取云端 manifest 失败: {}", e))?;
    let _ = fs::remove_file(&tmp);
    let val: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("解析云端 manifest 失败: {}", e))?;
    let arr = val
        .get("skins")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_and_manifest_cloud_update_detection() {
        // FIPS 180-4 test vectors
        let h_empty = Sha256::new();
        assert_eq!(
            h_empty.finish_hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut h_abc = Sha256::new();
        h_abc.update(b"abc");
        assert_eq!(
            h_abc.finish_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let tmp = std::env::temp_dir().join(format!(
            "zime_packs_sha_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("dicts/domains")).unwrap();
        fs::create_dir_all(tmp.join("layouts")).unwrap();

        let dict_path = tmp.join("dicts/domains/demo.dict.yaml");
        let layout_path = tmp.join("layouts/custom.json");
        // Write CRLF locally, expect canonical LF sha256 to match!
        fs::write(&dict_path, "name: demo\r\nword\t10\r\n").unwrap();
        fs::write(&layout_path, "{\"name\":\"old\"}\n").unwrap();

        let expected_dict_sha = {
            let mut h = Sha256::new();
            h.update(b"name: demo\nword\t10\n");
            h.finish_hex()
        };
        assert_eq!(
            local_canonical_sha256(&dict_path).as_deref(),
            Some(expected_dict_sha.as_str())
        );

        let manifest = serde_json::json!({
            "version": 1,
            "layouts": [
                {
                    "id": "custom",
                    "name": "Custom",
                    "path": "layouts/custom.json",
                    "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                    "size_bytes": 99
                }
            ],
            "dicts": {
                "base": [],
                "domains": [
                    {
                        "id": "demo",
                        "name": "Demo",
                        "path": "dicts/domains/demo.dict.yaml",
                        "sha256": expected_dict_sha,
                        "size_bytes": 20
                    }
                ],
                "demos": [],
                "games": { "genres": [], "titles": [] }
            }
        });
        fs::write(
            tmp.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let cat = load_manifest_catalog(&tmp);
        assert_eq!(cat["manifest_exists"], serde_json::json!(true));
        assert_eq!(cat["updates_available"], serde_json::json!(1));
        assert_eq!(
            cat["dicts"]["domains"][0]["has_update"],
            serde_json::json!(false)
        );
        assert_eq!(
            cat["layouts"][0]["has_update"],
            serde_json::json!(true)
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_locate_paths_order_is_app_root_packs_root_config_path() {
        let (app_root, packs_root, config_path) =
            locate_paths().expect("locate_paths should succeed");
        assert_eq!(
            packs_root,
            app_root.join("packs"),
            "packs_root must be <app_root>/packs, not swapped with app_root"
        );
        assert_eq!(
            config_path,
            app_root.join("config").join("zime_config.json"),
            "config_path must be <app_root>/config/zime_config.json"
        );
    }

    #[test]
    fn test_download_manager_friendly_titles_and_lifecycle() {
        assert!(friendly_title_for_rel("ngram/zh_trigram.bin").contains("词级"));
        assert!(friendly_title_for_rel("dicts/base/rime_ice_zh.tsv").contains("雾凇"));
        assert!(friendly_title_for_rel("shuangpin/xiaohe.json").contains("小鹤"));
        assert!(friendly_title_for_rel("manifest.json").contains("清单"));

        let fake_key = "test_fake_dl_lifecycle_key";
        let _cancel = try_enqueue_download(
            fake_key,
            "ngram/zh_trigram.bin",
            "https://github.com/Zhizhu0/zime-packs/releases/latest/download/zh_trigram.bin",
            Some(10_000),
        )
        .expect("enqueue");
        mutate_download_progress(fake_key, false, |p, _| {
            p.status = "downloading".to_string();
            p.bytes_downloaded = 5_000;
            p.speed_bps = 1_000.0;
            p.eta_seconds = Some(5.0);
        });
        let snap = download_progress_snapshot();
        assert!(snap["summary"]["active_count"].as_u64().unwrap() >= 1);
        assert!(snap["summary"]["total_speed_bps"].as_f64().unwrap() >= 1000.0);

        assert!(cancel_download(fake_key));
        let snap2 = download_progress_snapshot();
        let entry = snap2["downloads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == fake_key)
            .unwrap();
        assert_eq!(entry["status"], "cancelled");

        assert!(remove_download_record(fake_key));
        cleanup_cancel_flag(fake_key);
    }
}
