//! A long list with a field to search in it.

use std::rc::Rc;

use hale_ui::Item;
use hale_ui::prelude::*;

use crate::app::Msg;
use crate::words::fold;

pub struct Finder {
    pub search: String,
    /// The rows that match, by their number in the whole list.
    pub found: Vec<usize>,
    items: Rc<Vec<Item>>,
    /// Position in `found`.
    pub at: Option<usize>,
}

impl Finder {
    /// Everything, with row `chosen` picked.
    #[must_use]
    pub fn new(
        count: usize,
        chosen: usize,
        rank: impl Fn(usize, &str) -> Option<u8>,
        item: impl Fn(usize) -> Item,
    ) -> Self {
        let mut finder =
            Self { search: String::new(), found: Vec::new(), items: Rc::default(), at: None };
        finder.look_for(String::new(), count, rank, item);
        finder.at = finder.found.iter().position(|row| *row == chosen);
        finder
    }

    /// Shows only what matches, the best first; that one is picked.
    pub fn look_for(
        &mut self,
        search: String,
        count: usize,
        rank: impl Fn(usize, &str) -> Option<u8>,
        item: impl Fn(usize) -> Item,
    ) {
        let folded = fold(search.trim());
        self.search = search;
        let mut found: Vec<(u8, usize)> =
            (0..count).filter_map(|row| Some((rank(row, &folded)?, row))).collect();
        found.sort_unstable();
        self.found = found.into_iter().map(|(_, row)| row).collect();
        self.items = Rc::new(self.found.iter().map(|row| item(*row)).collect());
        self.at = (!self.found.is_empty()).then_some(0);
    }

    /// The number of the picked row in the whole list.
    #[must_use]
    pub fn chosen(&self) -> Option<usize> {
        self.found.get(self.at?).copied()
    }

    /// The field with the list below it.
    pub fn view(
        &self,
        label: Words,
        example: Words,
        search: impl Fn(String) -> Msg + 'static,
        pick: impl Fn(usize) -> Msg + 'static,
    ) -> Node<Msg> {
        let list: Node<Msg> = if self.found.is_empty() {
            text(t(
                "Buna uyan bir şey yok. Daha az harf yaz.",
                "Nothing matches. Type fewer letters.",
            ))
            .size(15.0)
            .ink(Ink::Text2)
            .height(FILL)
        } else {
            choice("found", self.items.clone(), self.at, pick).height(FILL)
        };
        col![
            field("search", label, &*self.search, search)
                .placeholder(example)
                .limit(60)
                .autofocus(),
            list
        ]
        .gap(8.0)
        .fill()
    }
}
