import os
import struct
from PIL import Image

palette = {
    '.': (0, 0, 0, 0),
    '#': (15, 23, 42, 255),    # Dark outline (#0F172A)
    'd': (30, 41, 59, 255),    # Dark slate (#1E293B)
    'G': (100, 116, 139, 255), # Slate gray (#64748B)
    'g': (148, 163, 184, 255), # Light slate (#94A3B8)
    'W': (255, 255, 255, 255), # White
    'B': (37, 99, 235, 255),   # Blue (#2563EB)
    'b': (59, 130, 246, 255),  # Bright blue (#3B82F6)
    'C': (56, 189, 248, 255),  # Cyan (#38BDF8)
    'c': (186, 230, 253, 255), # Pale cyan (#BAE6FD)
    'O': (249, 115, 22, 255),  # Orange (#F97316)
    'o': (245, 158, 11, 255),  # Amber (#F59E0B)
    'Y': (251, 191, 36, 255),  # Light amber (#FBBF24)
    'E': (16, 185, 129, 255),  # Emerald (#10B981)
    'e': (52, 211, 153, 255),  # Light emerald (#34D399)
    'R': (239, 68, 68, 255),   # Red (#EF4444)
    'r': (248, 113, 113, 255), # Light red (#F87171)
    'K': (2, 6, 23, 255),      # Black
}

app_logo_32 = [
    #01234567890123456789012345678901
    "................................", # 0
    "................................", # 1
    "..##########..........##########..", # wait: 2 + 10 + 8 + 10 + 2 = 32
    ".#bbbbbbbbbb#........#OOOOOOOOOO#.", # 3
    ".#bWbbbbbbWb#........#OWWWWWWWWO#.", # 4
    ".#bWbbbbbbWb#........#OWWWWWWWWO#.", # 5
    ".#bbWbbbbWbb#........#OOOOOOOOOO#.", # 6
    ".#bbWbbbbWbb#........#WWWWWWWWWW#.", # 7
    ".#bbbWbbWbbb#........#W########W#.", # 8
    ".#bbbWbbWbbb#........#W#YYYYYY#W#.", # 9
    ".#bbbbWWbbbb#........#W#YYYYYY#W#.", # 10
    ".#bbbbWWbbbb#...C....#W########W#.", # 11
    ".#bbbbbWbbbb#..cCE...#WWW####WWW#.", # 12
    ".############.EEEEEE.#WWW####WWW#.", # 13
    ".#dddddddddd#.EEEEEE.#WWW####WWW#.", # 14
    ".#dGEddddGEd#..cCE...#W########W#.", # 15
    ".#dGdGdGdGdd#...C....#W#CCCCCC#W#.", # 16
    ".#dddddddddd#........#W#CCCCCC#W#.", # 17
    ".#dGRddddGRd#........#W########W#.", # 18
    ".#dGdGdGdGdd#........#WWWWWWWWWW#.", # 19
    ".#dddddddddd#........#W########W#.", # 20
    ".#dGEddddGEd#........#W#EEEEEE#W#.", # 21
    ".#dGdGdGdGdd#........#W#EEEEEE#W#.", # 22
    ".#dddddddddd#........#W########W#.", # 23
    ".#bbbbbbbbbb#........#WWWWWWWWWW#.", # 24
    "..##########..........##########..", # 25
    "................................", # 26
    "................................", # 27
    "................................", # 28
    "................................", # 29
    "................................", # 30
    "................................", # 31
]
# Fix length of each row to exactly 32
# In row 2: '..##########..........##########..' -> 2+10+10+10 = 32? Wait: len('..##########..........##########..') = 2+10+10+10+2 = 34!
# Let's write a generator function that builds rows with precise dimensions!

def make_app_logo_32():
    rows = []
    # left: 12 chars, mid: 6 chars, right: 12 chars, left padding: 1, right padding: 1 -> 1+12+6+12+1 = 32
    left_side = [
        "............", # 0
        "............", # 1
        ".##########.", # 2
        "#bbbbbbbbbb#", # 3
        "#bWbbbbbbWb#", # 4
        "#bWbbbbbbWb#", # 5
        "#bbWbbbbWbb#", # 6
        "#bbWbbbbWbb#", # 7
        "#bbbWbbWbbb#", # 8
        "#bbbWbbWbbb#", # 9
        "#bbbbWWbbbb#", # 10
        "#bbbbWWbbbb#", # 11
        "#bbbbbWbbbb#", # 12
        "############", # 13
        "#dddddddddd#", # 14
        "#dGEddddGEd#", # 15
        "#dGdGdGdGdd#", # 16
        "#dddddddddd#", # 17
        "#dGRddddGRd#", # 18
        "#dGdGdGdGdd#", # 19
        "#dddddddddd#", # 20
        "#dGEddddGEd#", # 21
        "#dGdGdGdGdd#", # 22
        "#dddddddddd#", # 23
        "#bbbbbbbbbb#", # 24
        ".##########.", # 25
        "............", # 26
        "............", # 27
        "............", # 28
        "............", # 29
        "............", # 30
        "............", # 31
    ]

    mid = [
        "......", # 0
        "......", # 1
        "......", # 2
        "......", # 3
        "......", # 4
        "......", # 5
        "......", # 6
        "......", # 7
        "......", # 8
        "......", # 9
        "......", # 10
        "..C...", # 11
        ".cCE..", # 12
        "EEEEEE", # 13
        "EEEEEE", # 14
        ".cCE..", # 15
        "..C...", # 16
        "......", # 17
        "......", # 18
        "......", # 19
        "......", # 20
        "......", # 21
        "......", # 22
        "......", # 23
        "......", # 24
        "......", # 25
        "......", # 26
        "......", # 27
        "......", # 28
        "......", # 29
        "......", # 30
        "......", # 31
    ]

    right_side = [
        "............", # 0
        "............", # 1
        ".##########.", # 2
        "#OOOOOOOOOO#", # 3
        "#OWWWWWWWWO#", # 4
        "#OWWWWWWWWO#", # 5
        "#OOOOOOOOOO#", # 6
        "#WWWWWWWWWW#", # 7
        "#W########W#", # 8
        "#W#YYYYYY#W#", # 9
        "#W#YYYYYY#W#", # 10
        "#W########W#", # 11
        "#WWW####WWW#", # 12
        "#WWW####WWW#", # 13
        "#WWW####WWW#", # 14
        "#W########W#", # 15
        "#W#CCCCCC#W#", # 16
        "#W#CCCCCC#W#", # 17
        "#W########W#", # 18
        "#WWWWWWWWWW#", # 19
        "#W########W#", # 20
        "#W#EEEEEE#W#", # 21
        "#W#EEEEEE#W#", # 22
        "#W########W#", # 23
        "#WWWWWWWWWW#", # 24
        ".##########.", # 25
        "............", # 26
        "............", # 27
        "............", # 28
        "............", # 29
        "............", # 30
        "............", # 31
    ]

    for y in range(32):
        row = "." + left_side[y] + mid[y] + right_side[y] + "."
        assert len(row) == 32, f"y={y} len={len(row)}"
        rows.append(row)
    return rows

drop_zone_32 = [
    "................................", # 0
    "................................", # 1
    ".............######.............", # 2
    "............#CCCCCC#............", # 3
    "............#CWbbWC#............", # 4
    "............#CWbbWC#............", # 5
    "............#CWbbWC#............", # 6
    "............#CWbbWC#............", # 7
    "............#CWbbWC#............", # 8
    "............#CWbbWC#............", # 9
    "............#CWbbWC#............", # 10
    "..........###CWbbWC###..........", # 11
    ".........#CCCCCCCCCCCC#.........", # 12
    "..........#CEEEEEEEEC#..........", # 13
    "...........#CEEEEEEC#...........", # 14
    "............#CEEEEC#............", # 15
    ".............#CEEC#.............", # 16
    "..............#CC#..............", # 17
    "...............##...............", # 18
    "................................", # 19
    "..####....................####..", # 20
    "..#EE#....................#EE#..", # 21
    "..#EE#....................#EE#..", # 22
    "..#EE#....c.c.c..c.c.c....#EE#..", # 23
    "..#EE#....................#EE#..", # 24
    "..#EE#....................#EE#..", # 25
    "..#EEEEEEEEEEEEEEEEEEEEEEEEEE#..", # 26
    "..#EEEEEEEEEEEEEEEEEEEEEEEEEE#..", # 27
    "...##########################...", # 28
    "................................", # 29
    "................................", # 30
    "................................", # 31
]

add_file_16 = [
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
]

add_folder_16 = [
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
]

trash_16 = [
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
]

folder_open_16 = [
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
]

convert_play_16 = [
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
]

file_item_16 = [
    "...########.....",
    "...#dddddd##....",
    "...#dddddd#b#...",
    "...#dddddd###...",
    "...#dddddddd#...",
    "...#d######d#...",
    "...#d#bbbb#d#...",
    "...#d######d#...",
    "...#dddddddd#...",
    "...#d##dd##d#...",
    "...#d##dd##d#...",
    "...#dddddddd#...",
    "...#dddddddd#...",
    "...##########...",
    "................",
    "................",
]

folder_item_16 = [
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
]

check_ok_16 = [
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
]

remove_cross_16 = [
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
]

clear_log_16 = [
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
]

def render_grid(rows, pal=palette):
    h = len(rows)
    w = len(rows[0])
    img = Image.new("RGBA", (w, h))
    for y, r in enumerate(rows):
        assert len(r) == w, f"Row {y} len={len(r)} expected {w}"
        for x, ch in enumerate(r):
            img.putpixel((x, y), pal[ch])
    return img

def main():
    os.makedirs("assets", exist_ok=True)
    
    app_logo_rows = make_app_logo_32()
    app_logo_img = render_grid(app_logo_rows)
    
    # Save preview of app_logo at 1x, 2x, 4x, 8x
    app_logo_img.resize((128, 128), Image.NEAREST).save("assets/app_logo_preview.png")
    
    # Generate multi-size app_icon.ico using nearest-neighbor scaling
    icon_sizes = [(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    ico_images = [app_logo_img.resize(s, Image.NEAREST) for s in icon_sizes]
    ico_images[0].save(
        "assets/app_icon.ico",
        format="ICO",
        sizes=icon_sizes,
        append_images=ico_images[1:]
    )
    print("Generated assets/app_icon.ico (sizes: 16, 32, 48, 64, 128, 256)")
    
    icons_list = [
        ("app_logo", app_logo_img),
        ("drop_zone", render_grid(drop_zone_32)),
        ("add_file", render_grid(add_file_16)),
        ("add_folder", render_grid(add_folder_16)),
        ("trash", render_grid(trash_16)),
        ("folder_open", render_grid(folder_open_16)),
        ("convert_play", render_grid(convert_play_16)),
        ("file_item", render_grid(file_item_16)),
        ("folder_item", render_grid(folder_item_16)),
        ("check_ok", render_grid(check_ok_16)),
        ("remove_cross", render_grid(remove_cross_16)),
        ("clear_log", render_grid(clear_log_16)),
    ]
    
    # Create combined sprite sheet preview
    sheet = Image.new("RGBA", (400, 300), (22, 27, 34, 255))
    x_cur, y_cur = 20, 20
    for name, img in icons_list:
        scaled = img.resize((img.width * 2, img.height * 2), Image.NEAREST)
        if x_cur + scaled.width + 20 > 400:
            x_cur = 20
            y_cur += 70
        sheet.paste(scaled, (x_cur, y_cur), scaled)
        x_cur += scaled.width + 20
        
    sheet.save("assets/all_icons_preview.png")
    print("Generated assets/all_icons_preview.png")

if __name__ == "__main__":
    main()
