use eframe::egui;

pub struct PixelIcon {
    pub width: usize,
    pub height: usize,
    pub rows: &'static [&'static str],
    pub palette: &'static [(char, [u8; 4])],
}

impl PixelIcon {
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.width * self.height * 4);
        for row in self.rows {
            for ch in row.chars() {
                let color = self
                    .palette
                    .iter()
                    .find(|(c, _)| *c == ch)
                    .map(|(_, rgba)| *rgba)
                    .unwrap_or([0, 0, 0, 0]);
                bytes.extend_from_slice(&color);
            }
        }
        bytes
    }

    pub fn to_color_image(&self) -> egui::ColorImage {
        let rgba = self.to_rgba();
        egui::ColorImage::from_rgba_unmultiplied([self.width, self.height], &rgba)
    }

    pub fn to_scaled_color_image(&self, scale: usize) -> egui::ColorImage {
        let rgba = self.to_rgba();
        let sw = self.width * scale;
        let sh = self.height * scale;
        let mut scaled = Vec::with_capacity(sw * sh * 4);
        for y in 0..sh {
            let src_y = y / scale;
            for x in 0..sw {
                let src_x = x / scale;
                let idx = (src_y * self.width + src_x) * 4;
                scaled.extend_from_slice(&rgba[idx..idx + 4]);
            }
        }
        egui::ColorImage::from_rgba_unmultiplied([sw, sh], &scaled)
    }

    pub fn to_texture(&self, ctx: &egui::Context, name: &str) -> egui::TextureHandle {
        ctx.load_texture(
            name,
            self.to_color_image(),
            egui::TextureOptions::NEAREST,
        )
    }

    pub fn to_scaled_texture(
        &self,
        ctx: &egui::Context,
        name: &str,
        scale: usize,
    ) -> egui::TextureHandle {
        ctx.load_texture(
            name,
            self.to_scaled_color_image(scale),
            egui::TextureOptions::NEAREST,
        )
    }
}

pub const PALETTE: &[(char, [u8; 4])] = &[
    ('.', [0, 0, 0, 0]),           // Transparent
    ('#', [15, 23, 42, 255]),     // Dark outline (#0F172A)
    ('d', [30, 41, 59, 255]),     // Dark slate (#1E293B)
    ('G', [100, 116, 139, 255]),  // Slate gray (#64748B)
    ('g', [148, 163, 184, 255]),  // Light slate (#94A3B8)
    ('W', [255, 255, 255, 255]),  // Crisp white
    ('B', [37, 99, 235, 255]),    // Deep blue (#2563EB)
    ('b', [59, 130, 246, 255]),   // Bright blue (#3B82F6)
    ('C', [56, 189, 248, 255]),   // Cyan (#38BDF8)
    ('c', [186, 230, 253, 255]),  // Pale cyan (#BAE6FD)
    ('O', [249, 115, 22, 255]),   // Orange (#F97316)
    ('o', [245, 158, 11, 255]),   // Amber (#F59E0B)
    ('Y', [251, 191, 36, 255]),   // Light amber (#FBBF24)
    ('E', [16, 185, 129, 255]),   // Emerald (#10B981)
    ('e', [52, 211, 153, 255]),   // Light emerald (#34D399)
    ('R', [239, 68, 68, 255]),    // Red (#EF4444)
    ('r', [248, 113, 113, 255]),  // Light red (#F87171)
    ('K', [2, 6, 23, 255]),       // Black (#020617)
];

pub static APP_LOGO_ROWS: &[&str] = &[
    "................................",
    "................................",
    "..##########........##########..",
    ".#bbbbbbbbbb#......#OOOOOOOOOO#.",
    ".#bWbbbbbbWb#......#OWWWWWWWWO#.",
    ".#bWbbbbbbWb#......#OWWWWWWWWO#.",
    ".#bbWbbbbWbb#......#OOOOOOOOOO#.",
    ".#bbWbbbbWbb#......#WWWWWWWWWW#.",
    ".#bbbWbbWbbb#......#W########W#.",
    ".#bbbWbbWbbb#......#W#YYYYYY#W#.",
    ".#bbbbWWbbbb#......#W#YYYYYY#W#.",
    ".#bbbbWWbbbb#..C...#W########W#.",
    ".#bbbbbWbbbb#.cCE..#WWW####WWW#.",
    ".############EEEEEE#WWW####WWW#.",
    ".#dddddddddd#EEEEEE#WWW####WWW#.",
    ".#dGEddddGEd#.cCE..#W########W#.",
    ".#dGdGdGdGdd#..C...#W#CCCCCC#W#.",
    ".#dddddddddd#......#W#CCCCCC#W#.",
    ".#dGRddddGRd#......#W########W#.",
    ".#dGdGdGdGdd#......#WWWWWWWWWW#.",
    ".#dddddddddd#......#W########W#.",
    ".#dGEddddGEd#......#W#EEEEEE#W#.",
    ".#dGdGdGdGdd#......#W#EEEEEE#W#.",
    ".#dddddddddd#......#W########W#.",
    ".#bbbbbbbbbb#......#WWWWWWWWWW#.",
    "..##########........##########..",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
    "................................",
];

pub static APP_LOGO: PixelIcon = PixelIcon {
    width: 32,
    height: 32,
    rows: APP_LOGO_ROWS,
    palette: PALETTE,
};

pub static DROP_ZONE_ROWS: &[&str] = &[
    "................................",
    "................................",
    ".............######.............",
    "............#CCCCCC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "............#CWbbWC#............",
    "..........###CWbbWC###..........",
    ".........#CCCCCCCCCCCC#.........",
    "..........#CEEEEEEEEC#..........",
    "...........#CEEEEEEC#...........",
    "............#CEEEEC#............",
    ".............#CEEC#.............",
    "..............#CC#..............",
    "...............##...............",
    "................................",
    "..####....................####..",
    "..#EE#....................#EE#..",
    "..#EE#....................#EE#..",
    "..#EE#....c.c.c..c.c.c....#EE#..",
    "..#EE#....................#EE#..",
    "..#EE#....................#EE#..",
    "..#EEEEEEEEEEEEEEEEEEEEEEEEEE#..",
    "..#EEEEEEEEEEEEEEEEEEEEEEEEEE#..",
    "...##########################...",
    "................................",
    "................................",
    "................................",
];

pub static DROP_ZONE: PixelIcon = PixelIcon {
    width: 32,
    height: 32,
    rows: DROP_ZONE_ROWS,
    palette: PALETTE,
};

pub static ADD_FILE_ROWS: &[&str] = &[
    "....########....",
    "....#dddddd##...",
    "....#dddddd#b#..",
    "....#dddddd###..",
    "....#dddddddd#..",
    "....#dggggggd#..",
    "....#dddddddd#..",
    "....#dggggggd#..",
    "....#dddd#####..",
    "....#ddd#EEEEE#.",
    "....#dd#EEWWWE#.",
    "....#dd#EWWWWWE#",
    "....#dd#EEWWWE#.",
    "....#ddd#EEEEE#.",
    "....#dddd#####..",
    "....##########..",
];

pub static ADD_FILE: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: ADD_FILE_ROWS,
    palette: PALETTE,
};

pub static ADD_FOLDER_ROWS: &[&str] = &[
    "...#####........",
    "..#ooooo#.......",
    ".#ooooooo#######",
    "#oYYYYYYYYYYYYY#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooo..#####.#",
    "#oooooo.#EEEEE#.",
    "#oooooo#EEWWWE#.",
    "#oooooo#EWWWWWE#",
    "#oooooo#EEWWWE#.",
    "#oooooo.#EEEEE#.",
    "#oooooo..#####.#",
    "#oooooooooooooo#",
    ".##############.",
];

pub static ADD_FOLDER: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: ADD_FOLDER_ROWS,
    palette: PALETTE,
};

pub static TRASH_ROWS: &[&str] = &[
    "................",
    ".....######.....",
    "....#RRRRRR#....",
    "...############.",
    "..#RRRRRRRRRRRR#",
    "...############.",
    "....#RRRRRRRR#..",
    "....#RdRRdRRd#..",
    "....#RdRRdRRd#..",
    "....#RdRRdRRd#..",
    "....#RdRRdRRd#..",
    "....#RdRRdRRd#..",
    "....#RdRRdRRd#..",
    "....#RRRRRRRR#..",
    ".....########...",
    "................",
];

pub static TRASH: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: TRASH_ROWS,
    palette: PALETTE,
};

pub static FOLDER_OPEN_ROWS: &[&str] = &[
    "...#####........",
    "..#ooooo#.......",
    ".#ooooooo#######",
    "#oWWWWWWWWWWWWo#",
    "#oW..........Wo#",
    "#oW..######..Wo#",
    "#oW..........Wo#",
    "#oWWWWWWWWWWWWo#",
    "#oYYYYYYYYYYYYY#",
    ".#oYYYYYYYYYYY#.",
    "..#oYYYYYYYYY#..",
    "...#oYYYYYYY#...",
    "....#oYYYYY#....",
    ".....#oYYY#.....",
    "......#####.....",
    "................",
];

pub static FOLDER_OPEN: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: FOLDER_OPEN_ROWS,
    palette: PALETTE,
};

pub static CONVERT_PLAY_ROWS: &[&str] = &[
    "..##............",
    "..#EE##.........",
    "..#EEEE##.......",
    "..#EEEEEE##.....",
    "..#EWEEEEEE##...",
    "..#EWEEEEEEEE##.",
    "..#EWEEEEEEEEEE#",
    "..#EWEEEEEEEEEE#",
    "..#EWEEEEEEEE##.",
    "..#EWEEEEEE##...",
    "..#EEEEEE##.....",
    "..#EEEE##.......",
    "..#EE##.........",
    "..##............",
    "................",
    "................",
];

pub static CONVERT_PLAY: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: CONVERT_PLAY_ROWS,
    palette: PALETTE,
};

pub static FILE_ITEM_ROWS: &[&str] = &[
    "...########.....",
    "...#WWWWWW##....",
    "...#WWWWWW#b#...",
    "...#WWWWWW###...",
    "...#WWWWWWWW#...",
    "...#W######W#...",
    "...#W#CCCC#W#...",
    "...#W######W#...",
    "...#WWWWWWWW#...",
    "...#W##WW##W#...",
    "...#W##WW##W#...",
    "...#WWWWWWWW#...",
    "...#WWWWWWWW#...",
    "...##########...",
    "................",
    "................",
];

pub static FILE_ITEM: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: FILE_ITEM_ROWS,
    palette: PALETTE,
};

pub static FOLDER_ITEM_ROWS: &[&str] = &[
    "...#####........",
    "..#ooooo#.......",
    ".#ooooooo#######",
    "#oYYYYYYYYYYYYY#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    "#oooooooooooooo#",
    ".##############.",
    "................",
    "................",
];

pub static FOLDER_ITEM: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: FOLDER_ITEM_ROWS,
    palette: PALETTE,
};

pub static CHECK_OK_ROWS: &[&str] = &[
    "................",
    "..............#.",
    ".............#E#",
    "............#EE#",
    "...........#EEE#",
    "..........#EEEE#",
    ".#.......#EEEW#.",
    "#E#.....#EEEW#..",
    "#EE#...#EEEW#...",
    ".#EE#.#EEEW#....",
    "..#EEEEEEW#.....",
    "...#EEEEW#......",
    "....#EEW#.......",
    ".....#W#........",
    "......#.........",
    "................",
];

pub static CHECK_OK: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: CHECK_OK_ROWS,
    palette: PALETTE,
};

pub static REMOVE_CROSS_ROWS: &[&str] = &[
    "................",
    "..##........##..",
    ".#RR#......#RR#.",
    "..#RR#....#RR#..",
    "...#RR#..#RR#...",
    "....#RR##RR#....",
    ".....#RRRR#.....",
    "......#RR#......",
    "......#RR#......",
    ".....#RRRR#.....",
    "....#RR##RR#....",
    "...#RR#..#RR#...",
    "..#RR#....#RR#..",
    ".#RR#......#RR#.",
    "..##........##..",
    "................",
];

pub static REMOVE_CROSS: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: REMOVE_CROSS_ROWS,
    palette: PALETTE,
};

pub static CLEAR_LOG_ROWS: &[&str] = &[
    "..........#####.",
    ".........#ggggg#",
    "........#ggggg#.",
    ".......#ggggg#..",
    "......#ggggg#...",
    ".....#ggggg#....",
    "....#ggggg#.....",
    "...#ooooo#......",
    "..#ooooo#.......",
    ".#ooooo#........",
    "#ooooo#.........",
    "#YYYY#..........",
    "#YYY#...........",
    "##Y#............",
    ".##.............",
    "................",
];

pub static CLEAR_LOG: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: CLEAR_LOG_ROWS,
    palette: PALETTE,
};

pub static THEME_SUN_ROWS: &[&str] = &[
    ".......##.......",
    "......#YY#......",
    "..##...##...##..",
    "..#o#......#o#..",
    "...#..####..#...",
    "....#YYYYYY#....",
    ".##.#YoYYoY#.##.",
    "#YY##YYYYYY##YY#",
    ".##.#YYYYYY#.##.",
    "....#YoYYoY#....",
    "...#..####..#...",
    "..#o#......#o#..",
    "..##...##...##..",
    "......#YY#......",
    ".......##.......",
    "................",
];

pub static THEME_SUN: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: THEME_SUN_ROWS,
    palette: PALETTE,
};

pub static THEME_MOON_ROWS: &[&str] = &[
    "................",
    ".....######.....",
    "...##YYYYYY#....",
    "..#YYYYYYY#.....",
    ".#YYYYYY##...#..",
    ".#YYYYY#....#W#.",
    ".#YYYY#......#..",
    ".#YYYY#.........",
    ".#YYYY#....#....",
    ".#YYYYY#..#C#...",
    ".#YYYYYY#..#....",
    "..#YYYYYYY#.....",
    "...##YYYYYY#....",
    ".....######.....",
    "................",
    "................",
];

pub static THEME_MOON: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: THEME_MOON_ROWS,
    palette: PALETTE,
};

pub static THEME_SYSTEM_ROWS: &[&str] = &[
    "................",
    ".##############.",
    ".#gggggggggggg#.",
    ".#g##########g#.",
    ".#g#bbbWWCCC#g#.",
    ".#g#bbbWWCCC#g#.",
    ".#g#BBBBEEEE#g#.",
    ".#g#BBBBEEEE#g#.",
    ".#g##########g#.",
    ".#gggggggggggg#.",
    ".##############.",
    ".....######.....",
    ".....#dddd#.....",
    "...##########...",
    "...#gggggggg#...",
    "....########....",
];

pub static THEME_SYSTEM: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: THEME_SYSTEM_ROWS,
    palette: PALETTE,
};

pub static SAVE_FLOPPY_ROWS: &[&str] = &[
    "................",
    ".############...",
    ".#bWddddddWb##..",
    ".#bWddddddWb#b#.",
    ".#bWddddddWb#b#.",
    ".#bWddddddWb#b#.",
    ".#bW######Wb#b#.",
    ".#bbbbbbbbbbbb#.",
    ".#bWWWWWWWWWWb#.",
    ".#bW########Wb#.",
    ".#bWCCCCCCCCWb#.",
    ".#bW########Wb#.",
    ".#bWWWWWWWWWWb#.",
    ".#bWWWWWWWWWWb#.",
    ".##############.",
    "................",
];

pub static SAVE_FLOPPY: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: SAVE_FLOPPY_ROWS,
    palette: PALETTE,
};

pub static FOLDER_SEARCH_ROWS: &[&str] = &[
    "...#####........",
    "..#ooooo#.......",
    ".#ooooooo#######",
    "#oYYYYYYYYYYYYY#",
    "#oooooooooooooo#",
    "#oooo#####ooooo#",
    "#ooo#CCCCC#oooo#",
    "#ooo#CcCCC#oooo#",
    "#ooo#CCCCC#oooo#",
    "#oooo#####ooooo#",
    "#ooooooooo##ooo#",
    "#oooooooooo##oo#",
    "#ooooooooooo##o#",
    ".#############o#",
    "..............#.",
    "................",
];

pub static FOLDER_SEARCH: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: FOLDER_SEARCH_ROWS,
    palette: PALETTE,
};

pub static SETTINGS_GEAR_ROWS: &[&str] = &[
    "......####......",
    "......#gg#......",
    "..##..#gg#..##..",
    ".#gg##GGGG##gg#.",
    ".#gGGGGGGGGGGg#.",
    "..#GGG####GGG#..",
    "###GG#....#GG###",
    "#ggGG#....#GGgg#",
    "#ggGG#....#GGgg#",
    "###GG#....#GG###",
    "..#GGG####GGG#..",
    ".#gGGGGGGGGGGg#.",
    ".#gg##GGGG##gg#.",
    "..##..#gg#..##..",
    "......#gg#......",
    "......####......",
];

pub static SETTINGS_GEAR: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: SETTINGS_GEAR_ROWS,
    palette: PALETTE,
};

pub static LOG_CONSOLE_ROWS: &[&str] = &[
    "................",
    ".##############.",
    ".#dddddddddddd#.",
    ".#d#KKKKKKKK#d#.",
    ".#d#KeKKKKKK#d#.",
    ".#d#KKeKKKKK#d#.",
    ".#d#KeKKKKKK#d#.",
    ".#d#KKKWWWWK#d#.",
    ".#d#KKKKKKKK#d#.",
    ".#d#KKKKKKKK#d#.",
    ".#d##########d#.",
    ".#dddddddddddd#.",
    ".##############.",
    "................",
    "................",
    "................",
];

pub static LOG_CONSOLE: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: LOG_CONSOLE_ROWS,
    palette: PALETTE,
};

pub static STATUS_BUSY_ROWS: &[&str] = &[
    "..############..",
    "..#YYYYYYYYYY#..",
    "...#gWWWWWWg#...",
    "...#gWooooWg#...",
    "....#gWooWg#....",
    ".....#gWWg#.....",
    "......#oo#......",
    "......#oo#......",
    ".....#gWWg#.....",
    "....#gWccWg#....",
    "...#gWooooWg#...",
    "...#gWYYYYWg#...",
    "..#YYYYYYYYYY#..",
    "..############..",
    "................",
    "................",
];

pub static STATUS_BUSY: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: STATUS_BUSY_ROWS,
    palette: PALETTE,
};

pub static QUEUE_LIST_ROWS: &[&str] = &[
    ".....######.....",
    "....#oooooo#....",
    "..###YYYYYY###..",
    ".#d##YYYYYY##d#.",
    ".#dWWWWWWWWWWd#.",
    ".#dWEW#####WWd#.",
    ".#dWWWWWWWWWWd#.",
    ".#dWEW#####WWd#.",
    ".#dWWWWWWWWWWd#.",
    ".#dWbW#####WWd#.",
    ".#dWWWWWWWWWWd#.",
    ".#dWWWWWWWWWWd#.",
    ".#dWWWWWWWWWWd#.",
    ".#dddddddddddd#.",
    "..############..",
    "................",
];

pub static QUEUE_LIST: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: QUEUE_LIST_ROWS,
    palette: PALETTE,
};

pub static CHECK_BOX_OFF_ROWS: &[&str] = &[
    "................",
    ".##############.",
    ".#GGGGGGGGGGGG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GWWWWWWWWWWG#.",
    ".#GGGGGGGGGGGG#.",
    ".##############.",
    "................",
];

pub static CHECK_BOX_OFF: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: CHECK_BOX_OFF_ROWS,
    palette: PALETTE,
};

pub static CHECK_BOX_ON_ROWS: &[&str] = &[
    "................",
    ".##############.",
    ".#EEEEEEEEEEEE#.",
    ".#EEEEEEEEEEEE#.",
    ".#EEEEEEEEEWWE#.",
    ".#EEEEEEEEWWEE#.",
    ".#EEEEEEEWWEEE#.",
    ".#EEWEEEWWEEEE#.",
    ".#EEWWEEWEEEEE#.",
    ".#EEEWWWWEEEEE#.",
    ".#EEEEWWEEEEEE#.",
    ".#EEEEEEEEEEEE#.",
    ".#EEEEEEEEEEEE#.",
    ".#EEEEEEEEEEEE#.",
    ".##############.",
    "................",
];

pub static CHECK_BOX_ON: PixelIcon = PixelIcon {
    width: 16,
    height: 16,
    rows: CHECK_BOX_ON_ROWS,
    palette: PALETTE,
};

pub fn app_icon_data() -> egui::IconData {
    let rgba = APP_LOGO.to_rgba();
    egui::IconData {
        rgba,
        width: APP_LOGO.width as u32,
        height: APP_LOGO.height as u32,
    }
}

pub struct UiIcons {
    pub app_logo: egui::TextureHandle,
    pub drop_zone: egui::TextureHandle,
    pub add_file: egui::TextureHandle,
    pub add_folder: egui::TextureHandle,
    pub trash: egui::TextureHandle,
    pub folder_open: egui::TextureHandle,
    pub folder_search: egui::TextureHandle,
    pub save_floppy: egui::TextureHandle,
    pub settings_gear: egui::TextureHandle,
    pub log_console: egui::TextureHandle,
    pub theme_sun: egui::TextureHandle,
    pub theme_moon: egui::TextureHandle,
    pub theme_system: egui::TextureHandle,
    pub status_busy: egui::TextureHandle,
    pub queue_list: egui::TextureHandle,
    pub check_box_off: egui::TextureHandle,
    pub check_box_on: egui::TextureHandle,
    pub convert_play: egui::TextureHandle,
    pub file_item: egui::TextureHandle,
    pub folder_item: egui::TextureHandle,
    pub check_ok: egui::TextureHandle,
    pub remove_cross: egui::TextureHandle,
    pub clear_log: egui::TextureHandle,
}

impl UiIcons {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            app_logo: APP_LOGO.to_texture(ctx, "app_logo"),
            drop_zone: DROP_ZONE.to_texture(ctx, "drop_zone"),
            add_file: ADD_FILE.to_texture(ctx, "add_file"),
            add_folder: ADD_FOLDER.to_texture(ctx, "add_folder"),
            trash: TRASH.to_texture(ctx, "trash"),
            folder_open: FOLDER_OPEN.to_texture(ctx, "folder_open"),
            folder_search: FOLDER_SEARCH.to_texture(ctx, "folder_search"),
            save_floppy: SAVE_FLOPPY.to_texture(ctx, "save_floppy"),
            settings_gear: SETTINGS_GEAR.to_texture(ctx, "settings_gear"),
            log_console: LOG_CONSOLE.to_texture(ctx, "log_console"),
            theme_sun: THEME_SUN.to_texture(ctx, "theme_sun"),
            theme_moon: THEME_MOON.to_texture(ctx, "theme_moon"),
            theme_system: THEME_SYSTEM.to_texture(ctx, "theme_system"),
            status_busy: STATUS_BUSY.to_texture(ctx, "status_busy"),
            queue_list: QUEUE_LIST.to_texture(ctx, "queue_list"),
            check_box_off: CHECK_BOX_OFF.to_texture(ctx, "check_box_off"),
            check_box_on: CHECK_BOX_ON.to_texture(ctx, "check_box_on"),
            convert_play: CONVERT_PLAY.to_texture(ctx, "convert_play"),
            file_item: FILE_ITEM.to_texture(ctx, "file_item"),
            folder_item: FOLDER_ITEM.to_texture(ctx, "folder_item"),
            check_ok: CHECK_OK.to_texture(ctx, "check_ok"),
            remove_cross: REMOVE_CROSS.to_texture(ctx, "remove_cross"),
            clear_log: CLEAR_LOG.to_texture(ctx, "clear_log"),
        }
    }
}
