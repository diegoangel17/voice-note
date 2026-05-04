#[derive(Default)]
pub struct TextInput {
    pub content: String,
    pub cursor_position: usize,
}

impl TextInput {
    pub fn new() -> Self {
        Self {
            content: String::new(),
            cursor_position: 0,
        }
    }
    fn byte_index(&self) -> usize {
        self.content
            .char_indices()
            .map(|(i, _)| i)
            .nth(self.cursor_position)
            .unwrap_or(self.content.len())
    }

    pub fn insert_char(&mut self, c: char) {
        let idx = self.byte_index();
        self.content.insert(idx, c);
        self.cursor_position += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        let idx = self.byte_index();
        self.content.insert_str(idx, s);
        self.cursor_position += s.chars().count();
    }

    pub fn delete_char_back(&mut self) {
        if self.cursor_position > 0 {
            self.cursor_position -= 1;
            let idx = self.byte_index();
            self.content.remove(idx);
        }
    }

    pub fn move_left(&mut self) {
        self.cursor_position = self.cursor_position.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let max_len = self.content.chars().count();
        self.cursor_position = self.cursor_position.saturating_add(1).clamp(0, max_len);
    }

    pub fn clear(&mut self) {
        self.content.clear();
        self.cursor_position = 0;
    }
}
