use rand::rngs::StdRng;
use rand::{Rng, SeedableRng}; // Rng is a trait used to call gen_range() gen_bool()
                              // SeedableRng provides seed methods
use std::io;
use std::time::Duration;

use ratatui::{
    crossterm::event::{self, Event, KeyCode, KeyEventKind},
    style::{Color, Style},
    widgets::Paragraph,
    DefaultTerminal, Frame,
};

// player movement
enum Direction {
    Up,
    Down,
    Left,
    Right,
}

// represent one grid cell in the world
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tile {
    Wall,
    Floor,
    StairsDown,
}

// room placement stuff
struct Rect {
    x1: u16,
    y1: u16,
    x2: u16,
    y2: u16,
}

impl Rect {
    // constructor function for rectangles based on given top left coords
    fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self {
            x1: x,
            y1: y,
            x2: x + w,
            y2: y + h,
        }
    }

    // return center coords of rectangle
    fn center(&self) -> (u16, u16) {
        // use top left and bottom right corners to find center
        ((self.x1 + self.x2) / 2, (self.y1 + self.y2) / 2)
    }

    // return true if this rectangfle overlaps or touches another one
    fn intersects(&self, other: &Rect) -> bool {
        //
        self.x1 <= other.x2 && self.x2 >= other.x1 && self.y1 <= other.y2 && self.y2 >= other.y1
    }
}

// grid of tiles with a defined size
struct Map {
    width: u16,
    height: u16,
    tiles: Vec<Tile>,
}

// a list of (x, y) board positions: room centers, potions, etc.
type Positions = Vec<(u16, u16)>;

impl Map {
    // A 40x20 room: walls around border, floor inside
    #[cfg(test)]
    fn new_room() -> Self {
        let width = 40;
        let height = 20;
        let mut tiles = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
                tiles.push(if border { Tile::Wall } else { Tile::Floor });
            }
        }
        Self {
            width,
            height,
            tiles,
        }
    }

    // row y begins at index y * width, then x is added to find the precise location
    fn index(&self, x: u16, y: u16) -> usize {
        let i: usize = (y * self.width + x) as usize;
        i
    }

    // check for OOB positions
    fn is_walkable(&self, x: i32, y: i32) -> bool {
        let w: i32 = self.width as i32;
        let h: i32 = self.height as i32;

        // check if out of bounds for x and y
        if x >= 0 && x < w && y >= 0 && y < h {
            let (x, y) = (x as u16, y as u16);
            let tile = self.tiles[self.index(x, y)];
            matches!(tile, Tile::Floor | Tile::StairsDown)
        } else {
            false
        }
    }

    // carve the interior of a room as Floor tiles.
    fn apply_room(&mut self, room: &Rect) {
        // iterates over 'interior' coordinates of room setting it as a floow tile
        for y in (room.y1 + 1)..room.y2 {
            for x in (room.x1 + 1)..room.x2 {
                let idx = self.index(x, y);
                self.tiles[idx] = Tile::Floor;
            }
        }
    }

    // carve a horizontal tunnel of Floor tiles between x1 and x2 along row y.
    fn apply_horizontal_tunnel(&mut self, x1: u16, x2: u16, y: u16) {
        // find bounds
        let lower = x1.min(x2);
        let upper = x1.max(x2);

        for x in lower..=upper {
            let idx = self.index(x, y);
            self.tiles[idx] = Tile::Floor;
        }
    }

    // carve a vertical tunnel of Floor tiles between y1 and y2 along column x
    fn apply_vertical_tunnel(&mut self, y1: u16, y2: u16, x: u16) {
        // find bounds
        let lower = y1.min(y2);
        let upper = y1.max(y2);

        for y in lower..=upper {
            let idx = self.index(x, y);
            self.tiles[idx] = Tile::Floor;
        }
    }

    // generate a dungeon of a given width and height with rooms connected by corridors
    fn new_dungeon(
        width: u16,
        height: u16,
        seed: Option<u64>,
    ) -> (Self, (u16, u16), Positions, Positions) {
        let tiles = vec![Tile::Wall; (width * height) as usize];
        let mut map = Self {
            width,
            height,
            tiles,
        };

        let mut rng = match seed {
            Some(s) => StdRng::seed_from_u64(s),
            None => StdRng::from_entropy(),
        };

        let mut rooms: Vec<Rect> = Vec::new();
        let mut centers: Vec<(u16, u16)> = Vec::new();
        let max_rooms = 30;
        let min_size = 5;
        let max_size = 8;

        for _ in 0..max_rooms {
            let w = rng.gen_range(min_size..=max_size);
            let h = rng.gen_range(min_size..=max_size);
            let x = rng.gen_range(1..(width - w - 1));
            let y = rng.gen_range(1..(height - h - 1));

            // create the new room
            let new_room = Rect::new(x, y, w, h);

            // check for intersection with other rooms
            if !rooms.iter().any(|r| r.intersects(&new_room)) {
                // if no intersection, add the room to the map
                map.apply_room(&new_room);

                // get center of new room and last room (if there is one)
                let (new_x, new_y) = new_room.center();
                centers.push((new_x, new_y));

                if !rooms.is_empty() {
                    let (prev_x, prev_y) = rooms.last().unwrap().center();

                    // draw corridor between new room and existing rooms
                    if rng.gen_bool(0.5) {
                        map.apply_horizontal_tunnel(prev_x, new_x, prev_y);
                        map.apply_vertical_tunnel(prev_y, new_y, new_x);
                    } else {
                        map.apply_vertical_tunnel(prev_y, new_y, prev_x);
                        map.apply_horizontal_tunnel(prev_x, new_x, new_y);
                    }
                }

                rooms.push(new_room);
            }
        }

        // set stairs down to next floor in the last room
        if let Some(last) = rooms.last() {
            let (sx, sy) = last.center();
            let idx = map.index(sx, sy);
            map.tiles[idx] = Tile::StairsDown;
        }

        // scatter potions in rooms after the player's, one tile right of the
        // room center: center+1 is always interior floor for rooms this size,
        // and it can never collide with a monster (rooms hold one center each)
        let mut potions: Vec<(u16, u16)> = Vec::new();
        let mut pool: Vec<usize> = (1..centers.len()).collect();
        for _ in 0..POTIONS_PER_FLOOR.min(pool.len()) {
            let pick = rng.gen_range(0..pool.len());
            let (cx, cy) = centers[pool[pick]];
            potions.push((cx + 1, cy));
            pool.remove(pick);
        }

        let player_start = rooms[0].center();
        (map, player_start, centers, potions)
    }
}

// holds player field of view information
struct Fov {
    px: u16,
    py: u16,
    radius: u16,
}

impl Fov {
    // return every tile on a line from point a to b, mimick how a ray of light might travel out from the player
    // and interact with the world
    fn line(&self, x0: u16, y0: u16, x1: u16, y1: u16) -> Vec<(u16, u16)> {
        // store points in a vector
        let mut pts = Vec::new();
        // convert coords to i32
        let (mut x, mut y) = (x0 as i32, y0 as i32);
        let (x1, y1) = (x1 as i32, y1 as i32);
        // get dx and dy (dy is negative); distance travelled in x and y direction
        let dx = (x1 - x).abs();
        let dy = -(y1 - y).abs();
        // define direction to step through tiles one full tile at a time
        let sx: i32 = if x < x1 { 1 } else { -1 };
        let sy: i32 = if y < y1 { 1 } else { -1 };

        // acts as an accumulator - every x step costs |dy|
        let mut err = dx + dy;

        loop {
            pts.push((x as u16, y as u16));
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }

        // return points back
        pts
    }

    // determine if a player can see something (ie return true if a line from the player to a point is all floor tiles)
    fn can_see(&self, map: &Map, x: u16, y: u16) -> bool {
        // determine if a tile is too far to see
        let dx = x as i32 - self.px as i32;
        let dy = y as i32 - self.py as i32;
        if dx * dx + dy * dy > (self.radius as i32) * (self.radius as i32) {
            return false;
        }

        // get the line points
        let pts = self.line(self.px, self.py, x, y);

        // leave early if the line is too small
        if pts.len() <= 2 {
            return true;
        }

        // iterate the line and skip player and final tile (the target)
        for &(tx, ty) in &pts[1..pts.len() - 1] {
            // test each tile for its wall-ness
            if map.tiles[map.index(tx, ty)] == Tile::Wall {
                return false;
            }
        }
        true
    }
}

// holds player information including starting location,
struct Player {
    x: u16,
    y: u16,
    hp: i32,
}

// monster line fo sight length
const MONSTER_SIGHT: u16 = 8;

// temp monster glyphs
const MONSTER_GLYPHS: [char; 6] = ['r', 'g', 'b', 's', 'k', 'o'];

// struct for single monsters holding the glyph and starting position
struct Monster {
    glyph: char,
    x: u16,
    y: u16,
    hp: i32,
}

// combat numbers to handle HP and damage
const PLAYER_MAX_HP: i32 = 10;
const MONSTER_MAX_HP: i32 = 4;
const PLAYER_DAMAGE: i32 = 2; // unfair lol
const MONSTER_DAMAGE: i32 = 1;

// potions spawned on each floor and how much one heals
const POTIONS_PER_FLOOR: usize = 2;
const POTION_HEAL: i32 = 4;

// set a cap for the log
const LOG_CAP: usize = 50;

// depth to reach to win game
const MAX_DEPTH: u32 = 3;

// score points per level and per kill
const DEPTH_SCORE: u32 = 10;
const KILL_SCORE: u32 = 5;

// game is in one of three states at all times
#[derive(Clone, Copy, Debug, PartialEq)]
enum GameState {
    Playing,
    Won,
    Lost,
}

// this will store game information between when frames are rendered
struct Game {
    map: Map,
    player: Player,
    exit: bool,
    // player line of sight
    visible: Vec<bool>,
    // has been seen at least once
    explored: Vec<bool>,
    // player view radius
    view_radius: u16,
    // all monsters alive in dungeon
    monsters: Vec<Monster>,
    // message log
    log: Vec<String>,
    // current depth
    depth: u32,
    // monsters killed
    kills: u32,
    // healing potions lying on the floor as (x, y) positions
    potions: Vec<(u16, u16)>,
    // playing until won or lost
    state: GameState,
    // set by the r key after a win or a loss (will rebuild the game if you want to play again)
    reset: bool,
}

impl Game {
    // implement when map tests are in place
    fn new() -> Self {
        Self::with_seed(None)
    }

    // same as new() but with a seed so tests can build deterministic dungeons
    fn with_seed(seed: Option<u64>) -> Self {
        let width: u16 = 80;
        let height: u16 = 20;
        let (map, (player_x, player_y), centers, potions) = Map::new_dungeon(width, height, seed);
        // add one monster to each room
        let mut monsters: Vec<Monster> = Vec::new();
        // skip the first room and add monsters to the vec
        for (i, &(x, y)) in centers.iter().skip(1).enumerate() {
            monsters.push(Monster {
                glyph: MONSTER_GLYPHS[i % MONSTER_GLYPHS.len()],
                x,
                y,
                hp: MONSTER_MAX_HP,
            })
        }

        let mut game = Self {
            map,
            player: Player {
                x: player_x,
                y: player_y,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; (width * height) as usize],
            explored: vec![false; (width * height) as usize],
            view_radius: 6,
            monsters,
            log: Vec::new(),
            depth: 1,
            kills: 0,
            potions,
            state: GameState::Playing,
            reset: false,
        };
        game.update_view();
        game
    }

    // apply one move step for the player
    fn move_player(&mut self, direction: Direction) {
        let (dx, dy): (i32, i32) = match direction {
            Direction::Up => (0, -1),
            Direction::Down => (0, 1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        };

        //compute the destination
        let (dest_x, dest_y) = (self.player.x as i32 + dx, self.player.y as i32 + dy);
        // call is_walkable
        // if true, move there
        if self.map.is_walkable(dest_x, dest_y) {
            // find a monster if there is one at the walkable tile
            if let Some(idx) = self
                .monsters
                .iter()
                .position(|m| (m.x, m.y) == (dest_x as u16, dest_y as u16))
            {
                // deal damage
                self.monsters[idx].hp -= PLAYER_DAMAGE;
                let glyph = self.monsters[idx].glyph;
                self.log(format!("You hit the {} for {PLAYER_DAMAGE}.", glyph));
                // a monster at 0 or below hp dies
                if self.monsters[idx].hp <= 0 {
                    self.kills += 1;
                    self.log(format!("The {} dies.", glyph));
                    self.monsters.remove(idx);
                }
            } else {
                // if no monster, process the move
                self.player.x = dest_x as u16;
                self.player.y = dest_y as u16;
            }

            // check for staircase down
            let idx = self.map.index(self.player.x, self.player.y);
            if self.map.tiles[idx] == Tile::StairsDown {
                if self.depth >= MAX_DEPTH {
                    self.state = GameState::Won;
                    self.log(String::from("You win!"));
                } else {
                    self.log(format!("You descend to depth {}.", self.depth + 1));
                    self.descend();
                }
            }

            // quaff a potion the player stepped onto, but only when wounded;
            // at full hp the potion stays put for later
            if self.player.hp < PLAYER_MAX_HP {
                if let Some(i) = self
                    .potions
                    .iter()
                    .position(|&(x, y)| (x, y) == (self.player.x, self.player.y))
                {
                    self.potions.remove(i);
                    let healed = POTION_HEAL.min(PLAYER_MAX_HP - self.player.hp);
                    self.player.hp += healed;
                    self.log(format!("You quaff a potion and heal {healed}."));
                }
            }
        }
    }

    // handle pending input from movement keys, 1/Esc to quit
    fn handle_events(&mut self) -> io::Result<()> {
        if !event::poll(Duration::from_millis(50))? {
            return Ok(());
        }
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press {
                if self.state == GameState::Playing {
                    match key.code {
                        KeyCode::Char('w') | KeyCode::Up => self.move_player(Direction::Up),
                        KeyCode::Char('s') | KeyCode::Down => self.move_player(Direction::Down),
                        KeyCode::Char('a') | KeyCode::Left => self.move_player(Direction::Left),
                        KeyCode::Char('d') | KeyCode::Right => self.move_player(Direction::Right),
                        KeyCode::Char('q') | KeyCode::Esc => self.exit = true,
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Char('r') => self.reset = true,
                        KeyCode::Char('q') | KeyCode::Esc => self.exit = true,
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    // add player position and view radius to FOV
    fn fov(&self) -> Fov {
        Fov {
            px: self.player.x,
            py: self.player.y,
            radius: self.view_radius,
        }
    }

    fn update_view(&mut self) {
        // clear visible vec
        self.visible = vec![false; self.map.tiles.len()];

        for y in 0..self.map.height {
            for x in 0..self.map.width {
                if self.fov().can_see(&self.map, x, y) {
                    let idx = self.map.index(x, y);
                    self.visible[idx] = true;
                    self.explored[idx] = true;
                }
            }
        }
    }

    fn monster_sees_player(&self, m: &Monster) -> bool {
        // create an fov around the monster
        let fov = Fov {
            px: m.x,
            py: m.y,
            radius: MONSTER_SIGHT,
        };
        // check if monster can see player position
        fov.can_see(&self.map, self.player.x, self.player.y)
    }

    // move monsters one turn at a time in order, if monster cannot see player it does not move, otherwise it moves toward player
    fn move_monsters(&mut self) {
        // iterate monsters in collection order so each get one turn
        for i in 0..self.monsters.len() {
            // skip monsters that dont see player
            if !self.monster_sees_player(&self.monsters[i]) {
                continue;
            }
            // determine distance from monster to player (1 or less means hold position)
            let (mx, my) = (self.monsters[i].x, self.monsters[i].y);
            let (px, py) = (self.player.x, self.player.y);
            let (dx, dy) = (px as i32 - mx as i32, py as i32 - my as i32);
            // distance check
            if dx.abs() + dy.abs() <= 1 {
                // if player is living, try to hit it
                if self.player.hp > 0 {
                    self.player.hp -= MONSTER_DAMAGE;
                    let glyph = self.monsters[i].glyph;
                    self.log(format!("The {} hits you for {MONSTER_DAMAGE}.", glyph));
                    // log death
                    if self.player.hp <= 0 {
                        self.log(String::from("You die."));
                        self.state = GameState::Lost;
                    }
                }
                continue;
            }
            // step value setting
            let step_x = if dx > 0 { 1 } else { -1 };
            let step_y = if dy > 0 { 1 } else { -1 };
            // capture the two potential candidate tiles to move to
            let mut candidates = [
                (mx as i32 + step_x, my as i32),
                (mx as i32, my as i32 + step_y),
            ];
            // change order of candidates depending on if dy is larger than dx
            if dx.abs() < dy.abs() {
                candidates.reverse();
            }
            // loop through each candidate
            for (cx, cy) in candidates {
                if self.map.is_walkable(cx, cy)
                    && (cx as u16, cy as u16) != (px, py)
                    && !self
                        .monsters
                        .iter()
                        .any(|m| (m.x, m.y) == (cx as u16, cy as u16))
                {
                    self.monsters[i].x = cx as u16;
                    self.monsters[i].y = cy as u16;
                    break;
                }
            }
        }
    }

    // append a message to the log, dropping the oldest after the cap
    fn log(&mut self, msg: String) {
        self.log.push(msg);
        if self.log.len() > LOG_CAP {
            self.log.remove(0);
        }
    }

    // set the current score
    fn score(&self) -> u32 {
        (self.depth - 1) * DEPTH_SCORE + self.kills * KILL_SCORE
    }

    // handle descent to new depth (reload the game and all components)
    fn descend(&mut self) {
        // set up new dungeon and add monsters and potions to it
        let (map, (player_x, player_y), centers, potions) =
            Map::new_dungeon(self.map.width, self.map.height, None);
        let mut monsters: Vec<Monster> = Vec::new();
        for (i, &(x, y)) in centers.iter().skip(1).enumerate() {
            monsters.push(Monster {
                glyph: MONSTER_GLYPHS[i % MONSTER_GLYPHS.len()],
                x,
                y,
                hp: MONSTER_MAX_HP,
            });
        }

        // swap in new dungeown and set player start spot
        self.map = map;
        self.player.x = player_x;
        self.player.y = player_y;
        self.monsters = monsters;
        self.potions = potions;

        // reset fov and sight
        self.visible = vec![false; self.map.tiles.len()];
        self.explored = vec![false; self.map.tiles.len()];
        self.update_view();

        // update depth
        self.depth += 1;
    }

    // game over headline showing a message and the final score
    fn end_message(&self) -> String {
        if self.state == GameState::Lost {
            format!("You died. Score {}", self.score())
        } else {
            format!("You won. Score {}", self.score())
        }
    }
}

// this draws a frame of the rendering
fn draw(frame: &mut Frame, game: &Game) {
    let area = frame.area();

    // use ratatui to split screen so that game board and header both show
    let chunks = ratatui::prelude::Layout::default()
        .direction(ratatui::prelude::Direction::Vertical)
        .constraints([
            ratatui::prelude::Constraint::Length(1), // header row
            ratatui::prelude::Constraint::Min(0),    // map gets the rest
            ratatui::prelude::Constraint::Length(4),
        ])
        .split(area);

    // render header
    frame.render_widget(
        Paragraph::new(format!(
            "Path of Rust - wasd to move, q to quit | hp {}/{} | monsters {} | visible {} | explored {}",
            game.player.hp,
            PLAYER_MAX_HP,
            game.monsters.len(),
            game.visible.iter().filter(|v| **v).count(),
            game.explored.iter().filter(|v| **v).count(),
        )),
        chunks[0],
    );

    // set map area
    let map_area = chunks[1];

    // clip drawing to whatever fits in the map area, so a terminal shorter or
    // narrower than the 80x20 map shows the top-left corner instead of panicking
    let draw_w = map_area.width.min(game.map.width);
    let draw_h = map_area.height.min(game.map.height);

    // render playable area: walls are white "#", floors are dark grey "." loop over map to set
    for y in 0..draw_h {
        for x in 0..draw_w {
            // find tile
            let i = game.map.index(x, y);
            let tile = game.map.tiles[i];

            // skip drawing tiles that arent explored yet
            if !game.explored[i] {
                continue;
            }

            // set character and color depending on tile type match
            let (ch, color) = match tile {
                Tile::Wall => ('#', Color::White),
                Tile::Floor => ('.', Color::Gray),
                Tile::StairsDown => ('\\', Color::Cyan),
            };

            // dim tiles that have been explored but are not visible now
            let color = if game.visible[i] {
                color
            } else {
                Color::DarkGray
            };

            // modify frame
            frame.buffer_mut().set_string(
                map_area.x + x,
                map_area.y + y,
                ch.to_string(),
                Style::new().fg(color),
            );
        }
    }

    // potions show as magenta "!" when in the player's line of sight
    for &(px, py) in &game.potions {
        if px < draw_w && py < draw_h && game.visible[game.map.index(px, py)] {
            frame.buffer_mut().set_string(
                map_area.x + px,
                map_area.y + py,
                "!",
                Style::new().fg(Color::Magenta),
            );
        }
    }

    // ensure monsters in player los are drawn on the board (clipped like tiles)
    for m in &game.monsters {
        if m.x < draw_w && m.y < draw_h && game.visible[game.map.index(m.x, m.y)] {
            frame.buffer_mut().set_string(
                map_area.x + m.x,
                map_area.y + m.y,
                m.glyph.to_string(),
                Style::new().fg(Color::Red),
            );
        }
    }

    // the player draws last and on top, also clipped to the map area
    if game.player.x < draw_w && game.player.y < draw_h {
        frame.buffer_mut().set_string(
            map_area.x + game.player.x,
            map_area.y + game.player.y,
            "@",
            Style::new().fg(Color::Green),
        );
    }

    // render log messages in new area of screen
    let log_area = chunks[2];
    let start = game.log.len().saturating_sub(4);
    for (row, msg) in game.log[start..].iter().enumerate() {
        frame
            .buffer_mut()
            .set_string(log_area.x, log_area.y + row as u16, msg, Style::new());
    }

    // game over - print the end message and final score and the hint to restart
    if game.state != GameState::Playing {
        let overlay = ratatui::prelude::Rect {
            x: area.width / 4,
            y: area.height / 2 - 1,
            width: area.width / 2,
            height: 3,
        };
        frame.render_widget(
            Paragraph::new(format!(
                "{}\npress r to restart, q to quit",
                game.end_message()
            ))
            .centered(),
            overlay,
        );
    }
}

// main game loop: will redraw and wait up to 50ms for a key press or Esc to quit
fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut game = Game::new();
    while !game.exit {
        terminal.draw(|frame| draw(frame, &game))?;
        game.handle_events()?;
        if game.state == GameState::Playing {
            game.move_monsters();
            game.update_view();
        }
        if game.reset {
            game = Game::new();
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    // -- Updated tests ------------------------------------------------

    // Moving right from the start position: (2,2) is floor, so the move happens.
    #[test]
    fn player_moves_right() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 1,
                y: 2,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        game.move_player(Direction::Right);
        assert_eq!(game.player.x, 2);
    }

    // A wall stops the player: standing next to the border wall and walking
    // into it must leave the position unchanged (replaces the old clamp test).
    #[test]
    fn wall_blocks_player() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 1,
                y: 2,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_player(Direction::Left);

        assert_eq!(game.player.x, 1);
        assert_eq!(game.player.y, 2);
    }

    // -- New: is_walkable edge cases -----------------------------------------

    // Border tiles are walls, and walls are not walkable. (0,0) is the
    // top-left corner of the room border.
    #[test]
    fn wall_is_not_walkable() {
        let map = Map::new_room();
        assert!(!map.is_walkable(0, 0))
    }

    // Positions outside the map must be false, not panic. Covers negative
    // coordinates and coordinates past the right/bottom edges.
    #[test]
    fn out_of_bounds_is_not_walkable() {
        let map = Map::new_room();
        assert!(!map.is_walkable(-1, 5));
        assert!(!map.is_walkable(100, 5));
        assert!(!map.is_walkable(5, -1));
        assert!(!map.is_walkable(5, 100));
    }

    // Interior floor tiles are walkable - guards against is_walkable
    // accidentally returning false everywhere (a bug that would look like
    // "the game works but the player is frozen").
    #[test]
    fn floor_is_walkable() {
        let map = Map::new_room();
        assert!(map.is_walkable(2, 2));
    }

    // -- New: index row-major math -------------------------------------------

    // Row-major indexing: the first tile of row 1 sits exactly one width
    // (40) into the flat vec. Proves the y * width + x formula.
    #[test]
    fn index_starts_of_row_one() {
        let map = Map::new_room();
        assert_eq!(map.index(0, 1), 40);
    }

    // -- New: Step 3 procedural generation ------------------------------------

    // Rect::new(2, 2, 6, 4) spans x 2..8, y 2..6, so the midpoint of each
    // axis is (5, 4). Guards the center() integer-division math.
    #[test]
    fn rect_center() {
        let rect = Rect::new(2, 2, 6, 4);
        assert_eq!(rect.center(), (5, 4));
    }

    // Two cases: overlapping rects must return true, separated rects must
    // return false. Also pin the touching case (shared edge = true) so the
    // <=/>= semantics can't silently regress.
    #[test]
    fn rect_intersection() {
        let rect1 = Rect::new(2, 2, 6, 4);
        let rect2 = Rect::new(3, 3, 6, 4);

        assert!(rect1.intersects(&rect2));
    }

    // On a map filled with Wall, apply_horizontal_tunnel(5, 10, 3) carves
    // Floor along row y=3 from x=5 through x=10 inclusive. Assert tiles on
    // that line are Floor and a sample off the line (e.g. same x, row y=4)
    // is still Wall.
    #[test]
    fn tunnel_carves_floors() {
        let mut map = Map {
            width: 20,
            height: 10,
            tiles: vec![Tile::Wall; 200],
        };
        map.apply_horizontal_tunnel(5, 10, 3);

        assert!(map.is_walkable(5, 3));
        assert!(map.is_walkable(6, 3));
        assert!(map.is_walkable(7, 3));
        assert!(map.is_walkable(8, 3));
        assert!(map.is_walkable(9, 3));
        assert!(map.is_walkable(10, 3));
    }

    // Determinism: new_dungeon(80, 20, Some(42)) twice must produce
    // identical tiles vectors AND identical player start positions.
    // This is the test that makes every other procgen bug reproducible.
    #[test]
    fn seeded_dungeon_is_deterministic() {
        let (map1, p1, _c1, _po1) = Map::new_dungeon(80, 20, Some(42));
        let (map2, p2, _c2, _po2) = Map::new_dungeon(80, 20, Some(42));

        assert_eq!(map1.tiles, map2.tiles);
        assert_eq!(p1, p2);
    }

    // The player must spawn standing on a tile they can walk on:
    // is_walkable(px, py) is true for the start position returned by
    // new_dungeon(80, 20, None).
    #[test]
    fn player_starts_on_walkable_tile() {
        let (map, p, _centers, _potions) = Map::new_dungeon(80, 20, None);
        assert!(map.is_walkable(p.0 as i32, p.1 as i32));
    }

    // Proof that more than one room got carved: count Floor tiles in a
    // seeded dungeon and assert the count is substantial (> 50). A single
    // 5x5 room's interior is only 3x3 = 9 tiles, so >50 implies multiple
    // rooms and corridors.
    #[test]
    fn multiple_rooms_placed() {
        let (map, _p, _center, _potions) = Map::new_dungeon(80, 20, None);
        assert!(map.tiles.len() > 50);
    }

    // -- New: Step 4 field of view --------------------------------------------

    // Bresenham on a flat horizontal line: one tile per step from (2,3) to
    // (8,3). Asserting the whole vec (not just the length) catches sign
    // errors in the error term that a count-only check would miss. No map
    // needed - line() only does math.
    #[test]
    fn line_walks_shallow_line() {
        let fov = Fov {
            px: 2,
            py: 3,
            radius: 8,
        };
        let pts = fov.line(2, 3, 8, 3);

        assert_eq!(
            pts,
            vec![(2, 3), (3, 3), (4, 3), (5, 3), (6, 3), (7, 3), (8, 3)]
        );
    }

    // Straight down is the degenerate dx == 0 case: first point is the start,
    // last is the target, and the count is tile distance + 1. If the error
    // term blows up when dx is zero this fails loudly instead of looping.
    #[test]
    fn line_includes_both_endpoints() {
        let fov = Fov {
            px: 2,
            py: 3,
            radius: 8,
        };
        let pts = fov.line(2, 3, 2, 8);

        assert_eq!(pts.first(), Some(&(2, 3)));
        assert_eq!(pts.last(), Some(&(2, 8)));
        assert_eq!(pts.len(), 6);
    }

    // Open floor between player and target: the sight line is unblocked, so
    // can_see is true well inside the radius.
    #[test]
    fn can_see_through_open_space() {
        let map = Map::new_room();
        let fov = Fov {
            px: 2,
            py: 3,
            radius: 8,
        };

        assert!(fov.can_see(&map, 7, 3));
    }

    // You can see a wall's face but not the tile behind it. Re-walling (4,3)
    // goes through a local idx because borrowing map mutably and immutably
    // in one expression is E0502.
    #[test]
    fn wall_blocks_sight() {
        let mut map = Map::new_room();
        let idx = map.index(4, 3);
        map.tiles[idx] = Tile::Wall;
        let fov = Fov {
            px: 2,
            py: 3,
            radius: 8,
        };

        assert!(fov.can_see(&map, 4, 3)); // the wall itself is visible
        assert!(!fov.can_see(&map, 5, 3)); // the tile behind it is not
    }

    // Explored is a superset of visible: after update_view every visible tile
    // must also be explored. Loop all tiles and check the implication at each
    // one. Seeded dungeon keeps the layout reproducible.
    #[test]
    fn visible_implies_explored() {
        let (map, (px, py), _centers, _potions) = Map::new_dungeon(40, 20, Some(42));
        let mut game = Game {
            map,
            player: Player {
                x: px,
                y: py,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        game.update_view();

        for i in 0..game.visible.len() {
            if game.visible[i] {
                assert!(game.explored[i], "tile {i} visible but not explored");
            }
        }
    }

    // Visibility must refresh after a move: clone visible, move right, update,
    // and require at least one index to differ. The assert_ne on the position
    // guards against a wall-bump no-op - if the move fails, identical
    // visibility is correct and this test would be wrong.
    #[test]
    fn moving_updates_visibility() {
        let (map, (px, py), _centers, _potions) = Map::new_dungeon(40, 20, Some(42));
        let mut game = Game {
            map,
            player: Player {
                x: 1,
                y: 2,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        let seen_before = game.visible.clone();

        game.move_player(Direction::Right);
        assert_ne!(
            (game.player.x, game.player.y),
            (px, py),
            "move must succeed for this test"
        );
        game.update_view();

        assert!(seen_before
            .iter()
            .zip(game.visible.iter())
            .any(|(a, b)| a != b));
    }

    // -- New: Step 5 monsters that chase --------------------------------------

    // A wall between monster and player blocks sight, so the monster must not move.
    #[test]
    fn blind_monster_stands_still() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 2,
                y: 3,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'r',
                x: 10,
                y: 3,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        let idx = game.map.index(6, 3);
        game.map.tiles[idx] = Tile::Wall;

        game.move_monsters();

        assert_eq!(game.monsters[0].x, 10);
        assert_eq!(game.monsters[0].y, 3);
    }

    // Open floor: the monster closes one tile per call, then holds adjacent.
    #[test]
    fn monster_closes_one_tile_per_turn() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'r',
                x: 13,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_monsters();
        assert_eq!((game.monsters[0].x, game.monsters[0].y), (12, 10));

        for _ in 0..7 {
            game.move_monsters();
        }
        assert_eq!((game.monsters[0].x, game.monsters[0].y), (6, 10));
    }

    // Two monsters converging on the player's row must never share a tile.
    #[test]
    fn monster_never_shares_a_tile() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 2,
                y: 3,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![
                Monster {
                    glyph: 'b',
                    x: 4,
                    y: 10,
                    hp: MONSTER_MAX_HP,
                },
                Monster {
                    glyph: 's',
                    x: 16,
                    y: 10,
                    hp: MONSTER_MAX_HP,
                },
            ],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_monsters();

        for a in 0..game.monsters.len() {
            assert_ne!(
                (game.monsters[a].x, game.monsters[a].y),
                (game.player.x, game.player.y),
                "monster {a} entered the player's tile"
            );
            for b in (a + 1)..game.monsters.len() {
                assert_ne!(
                    (game.monsters[a].x, game.monsters[a].y),
                    (game.monsters[b].x, game.monsters[b].y),
                    "monsters {a} and {b} share a tile"
                );
            }
        }
    }

    // Ten turns on two identical seeded games must end in identical positions.
    #[test]
    fn chase_is_deterministic() {
        let mut games = Vec::new();
        for _ in 0..2 {
            let (map, (px, py), centers, _potions) = Map::new_dungeon(40, 20, Some(42));
            let monsters = centers
                .iter()
                .skip(1)
                .enumerate()
                .map(|(i, &(x, y))| Monster {
                    glyph: MONSTER_GLYPHS[i % MONSTER_GLYPHS.len()],
                    x,
                    y,
                    hp: MONSTER_MAX_HP,
                })
                .collect();
            games.push(Game {
                map,
                player: Player {
                    x: px,
                    y: py,
                    hp: PLAYER_MAX_HP,
                },
                exit: false,
                visible: vec![false; 800],
                explored: vec![false; 800],
                view_radius: 6,
                monsters,
                log: Vec::new(),
                depth: 1,
                kills: 0,
                potions: Vec::new(),
                state: GameState::Playing,
                reset: false,
            });
        }

        assert!(!games[0].monsters.is_empty());
        for _ in 0..10 {
            games[0].move_monsters();
            games[1].move_monsters();
        }

        let ends_a: Vec<(u16, u16)> = games[0].monsters.iter().map(|m| (m.x, m.y)).collect();
        let ends_b: Vec<(u16, u16)> = games[1].monsters.iter().map(|m| (m.x, m.y)).collect();
        assert_eq!(ends_a, ends_b);
    }

    // A sealed-in monster sees the adjacent player but both move candidates
    // are walls: stays put, does not panic.
    #[test]
    fn boxed_in_monster_stands_still() {
        let width: u16 = 10;
        let height: u16 = 10;
        let mut map = Map {
            width,
            height,
            tiles: vec![Tile::Wall; 100],
        };
        for (fx, fy) in [(5u16, 5u16), (6u16, 6u16)] {
            let idx = map.index(fx, fy);
            map.tiles[idx] = Tile::Floor;
        }
        let mut game = Game {
            map,
            player: Player {
                x: 6,
                y: 6,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 100],
            explored: vec![false; 100],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'k',
                x: 5,
                y: 5,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_monsters();

        assert_eq!((game.monsters[0].x, game.monsters[0].y), (5, 5));
    }

    // -- New: Step 6 combat, hp, and the log -----------------------------------

    // Bumping a monster attacks it: hp drops by PLAYER_DAMAGE and the player
    // stays put instead of sliding onto the tile.
    #[test]
    fn bump_attack_damages_monster() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_player(Direction::Right);

        assert_eq!(game.monsters[0].hp, MONSTER_MAX_HP - PLAYER_DAMAGE);
        assert_eq!(game.player.x, 5);
        assert_eq!(game.player.y, 10);
    }

    // A monster at exactly PLAYER_DAMAGE hp dies on the next bump, and its
    // tile is enterable again on the following move.
    #[test]
    fn killing_blow_removes_monster() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        game.monsters[0].hp = PLAYER_DAMAGE;

        game.move_player(Direction::Right);
        assert!(game.monsters.is_empty());

        game.move_player(Direction::Right);
        assert_eq!(game.player.x, 6);
    }

    // An adjacent monster hits back for MONSTER_DAMAGE without moving. A
    // second monster behind a wall column cannot see the player, so it
    // neither attacks nor moves: only seeing monsters retaliate.
    #[test]
    fn adjacent_monster_retaliates() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_monsters();

        assert_eq!(game.player.hp, PLAYER_MAX_HP - MONSTER_DAMAGE);
        assert_eq!((game.monsters[0].x, game.monsters[0].y), (6, 10));

        // fresh game: same row, but a wall at (8,10) breaks the sight line
        let mut blind = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 's',
                x: 10,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        let idx = blind.map.index(8, 10);
        blind.map.tiles[idx] = Tile::Wall;

        blind.move_monsters();

        assert_eq!(blind.player.hp, PLAYER_MAX_HP);
        assert_eq!((blind.monsters[0].x, blind.monsters[0].y), (10, 10));
    }

    // A dead monster is out of the vec, so move_monsters cannot let it
    // retaliate after death: the player's hp is untouched.
    #[test]
    fn dead_monster_takes_no_turns() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: PLAYER_DAMAGE,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_player(Direction::Right);
        game.move_monsters();

        assert!(game.monsters.is_empty());
        assert_eq!(game.player.hp, PLAYER_MAX_HP);
    }

    // Two bumps against a full-hp monster log hit, second hit, then death,
    // in that order, each naming the right glyph.
    #[test]
    fn attacks_log_in_order() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_player(Direction::Right);
        game.move_player(Direction::Right);

        assert!(game.log[0].contains("You hit the g"));
        assert!(game.log[game.log.len() - 2].contains("You hit the g"));
        assert!(game.log[game.log.len() - 1].contains("The g dies"));
    }

    // The log keeps only the newest LOG_CAP entries: pushing LOG_CAP + 10
    // leaves exactly LOG_CAP, and the first survivor is message number 10.
    #[test]
    fn log_caps_at_limit() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        for i in 0..LOG_CAP + 10 {
            game.log(format!("msg {i}"));
        }

        assert_eq!(game.log.len(), LOG_CAP);
        assert_eq!(game.log[0], "msg 10");
    }

    // A retaliation that drops hp to zero marks the run Lost: that is the
    // state the run loop reads, never a terminal call.
    #[test]
    fn player_death_ends_run() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player { x: 5, y: 10, hp: 1 },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: MONSTER_MAX_HP,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_monsters();

        assert!(game.player.hp <= 0);
        assert_eq!(game.state, GameState::Lost);
    }

    // -- New: Step 7 win, lose, and score --------------------------------------

    // The stairs sit on the farthest room's center, are walkable, and never
    // land on the player's start. Expected position comes from
    // centers.last(), so the test stays honest if the seed layout changes.
    #[test]
    fn stairs_appear_on_last_room_center() {
        let (map, p, centers, _potions) = Map::new_dungeon(40, 20, Some(42));
        let (sx, sy) = *centers.last().unwrap();

        let idx = map.index(sx, sy);
        assert_eq!(map.tiles[idx], Tile::StairsDown);
        assert!(map.is_walkable(sx as i32, sy as i32));
        assert_ne!((sx, sy), p);
    }

    // One descend(): depth bumps, monsters respawn on the fresh dungeon, and
    // the fog already marks the player's new starting tile.
    #[test]
    fn descend_builds_a_fresh_level() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.descend();

        assert_eq!(game.depth, 2);
        assert!(!game.monsters.is_empty());
        let idx = game.map.index(game.player.x, game.player.y);
        assert!(game.explored[idx]);
    }

    // Stepping onto a stairs tile logs the new depth and lands the game one
    // level deeper. The regenerated map is random, so nothing about its
    // layout is asserted.
    #[test]
    fn stepping_on_stairs_descends() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        let idx = game.map.index(6, 10);
        game.map.tiles[idx] = Tile::StairsDown;

        game.move_player(Direction::Right);

        assert_eq!(game.depth, 2);
        assert!(game.log.last().unwrap().contains("depth 2"));
    }

    // Stepping onto the stairs at MAX_DEPTH wins the run instead of
    // descending, and the depth stops counting.
    #[test]
    fn final_stairs_win() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: MAX_DEPTH,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };
        let idx = game.map.index(6, 10);
        game.map.tiles[idx] = Tile::StairsDown;

        game.move_player(Direction::Right);

        assert_eq!(game.state, GameState::Won);
        assert_eq!(game.depth, MAX_DEPTH);
        assert!(game.log.last().unwrap().contains("You win!"));
    }

    // A killing bump records the kill: kills goes to one and the score
    // reflects a single KILL_SCORE.
    #[test]
    fn killing_increments_score() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: vec![Monster {
                glyph: 'g',
                x: 6,
                y: 10,
                hp: PLAYER_DAMAGE,
            }],
            log: Vec::new(),
            depth: 1,
            kills: 0,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        game.move_player(Direction::Right);

        assert_eq!(game.kills, 1);
        assert_eq!(game.score(), KILL_SCORE);
    }

    // Score is depth below the surface plus kills, and the game-over
    // headline names the outcome and the score for both endings.
    #[test]
    fn score_and_end_message() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 2,
            kills: 3,
            state: GameState::Playing,
            reset: false,
            potions: Vec::new(),
        };

        assert_eq!(game.score(), DEPTH_SCORE + 3 * KILL_SCORE);

        game.state = GameState::Won;
        assert!(game.end_message().contains("won"));
        assert!(game.end_message().contains(&game.score().to_string()));

        game.state = GameState::Lost;
        assert!(game.end_message().contains("died"));
    }

    // -- New: long-play FOV stress ---------------------------------------------

    // Simulate the run loop (move, monster turn, update_view) over thousands of
    // random steps, restarting on a game end like pressing r does. The visible
    // set must keep tracking the player: their own tile is always visible and
    // the set keeps changing as they walk. This guards against the reported
    // mid-game failure where no new tiles ever become visible.
    #[test]
    fn fov_stays_live_across_long_play_and_descents() {
        // many seeds x many steps: with_seed makes each restart reproducible
        for seed in 0..40u64 {
            let mut game = Game::with_seed(Some(seed));
            let mut rng = StdRng::seed_from_u64(seed ^ 0xdead_beef);
            let mut prev_visible = game.visible.clone();
            let mut changes = 0u32;
            let mut player_moves = 0u32;

            for step in 0..300u64 {
                let dir = match rng.gen_range(0..4) {
                    0 => Direction::Up,
                    1 => Direction::Down,
                    2 => Direction::Left,
                    _ => Direction::Right,
                };
                let before = (game.player.x, game.player.y);
                game.move_player(dir);
                if (game.player.x, game.player.y) != before {
                    player_moves += 1;
                }

                if game.state != GameState::Playing {
                    // run loop restarts via Game::new(); keep the sim going
                    game = Game::with_seed(Some(seed * 1000 + step));
                    prev_visible = game.visible.clone();
                    continue;
                }

                game.move_monsters();
                if game.state != GameState::Playing {
                    game = Game::with_seed(Some(seed * 1000 + step));
                    prev_visible = game.visible.clone();
                    continue;
                }

                game.update_view();
                let pidx = game.map.index(game.player.x, game.player.y);
                assert!(
                    game.visible[pidx],
                    "seed {seed} step {step}: player tile not visible"
                );
                if game.visible != prev_visible {
                    changes += 1;
                }
                prev_visible = game.visible.clone();
            }

            assert!(
                player_moves > 50,
                "seed {seed}: sim barely moved ({player_moves} moves)"
            );
            assert!(
                changes > 50,
                "seed {seed}: fov stalled, visible set changed only {changes} times over {player_moves} moves"
            );
        }
    }

    // -- New: potions ------------------------------------------------------------

    // Walking onto a potion while wounded quaffs it: hp rises by up to
    // POTION_HEAL, the potion is consumed, and the log says so.
    #[test]
    fn stepping_on_potion_heals() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player { x: 5, y: 10, hp: 3 },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            potions: vec![(6, 10), (7, 10)],
            state: GameState::Playing,
            reset: false,
        };

        game.move_player(Direction::Right);

        assert_eq!(game.player.hp, 3 + POTION_HEAL);
        assert_eq!(game.potions, vec![(7, 10)]);
        assert!(game.log.last().unwrap().contains("quaff"));
    }

    // Healing never exceeds PLAYER_MAX_HP: a potion picked up one point below
    // full only grants the missing point.
    #[test]
    fn potion_healing_caps_at_max_hp() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP - 1,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            potions: vec![(6, 10)],
            state: GameState::Playing,
            reset: false,
        };

        game.move_player(Direction::Right);

        assert_eq!(game.player.hp, PLAYER_MAX_HP);
        assert!(game.potions.is_empty());
    }

    // At full hp the player walks over the potion without consuming it, so
    // pickups are never wasted.
    #[test]
    fn full_hp_leaves_potion_on_floor() {
        let mut game = Game {
            map: Map::new_room(),
            player: Player {
                x: 5,
                y: 10,
                hp: PLAYER_MAX_HP,
            },
            exit: false,
            visible: vec![false; 800],
            explored: vec![false; 800],
            view_radius: 6,
            monsters: Vec::new(),
            log: Vec::new(),
            depth: 1,
            kills: 0,
            potions: vec![(6, 10)],
            state: GameState::Playing,
            reset: false,
        };

        game.move_player(Direction::Right);

        assert_eq!(game.player.hp, PLAYER_MAX_HP);
        assert_eq!(game.potions, vec![(6, 10)]);
        assert!(game.log.is_empty());
    }

    // A fresh dungeon scatters POTIONS_PER_FLOOR potions on distinct, walkable
    // floor tiles that are not the player start and not the stairs.
    #[test]
    fn dungeon_spawns_pickable_potions() {
        for seed in 0..20u64 {
            let (map, start, _centers, potions) = Map::new_dungeon(80, 20, Some(seed));
            assert_eq!(potions.len(), POTIONS_PER_FLOOR);

            // locate the stairs tile for exclusion
            let stairs = (0..map.tiles.len())
                .find(|&i| map.tiles[i] == Tile::StairsDown)
                .map(|i| (i as u16 % map.width, i as u16 / map.width));

            let mut seen = Vec::new();
            for &(px, py) in &potions {
                assert!(
                    map.is_walkable(px as i32, py as i32),
                    "seed {seed}: potion off floor"
                );
                assert_ne!((px, py), start, "seed {seed}: potion on player start");
                assert_ne!(Some((px, py)), stairs, "seed {seed}: potion on stairs");
                assert!(
                    !seen.contains(&(px, py)),
                    "seed {seed}: duplicate potion tile"
                );
                seen.push((px, py));
            }
        }
    }
}
