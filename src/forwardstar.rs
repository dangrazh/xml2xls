use std::collections::HashMap;

const NILVALUE: usize = usize::MAX;

#[derive(Debug, Clone)]
pub struct ForwardStar {
    node_caption: Vec<String>,
    node_caption_idx: HashMap<String, usize>,
    first_link: Vec<usize>,
    to_node: Vec<usize>,
    pub num_links: usize,
    pub num_nodes: usize,
    pub selected_node: usize,
}

impl ForwardStar {
    pub fn new() -> ForwardStar {
        ForwardStar {
            node_caption: Vec::new(),
            node_caption_idx: HashMap::new(),
            first_link: Vec::new(),
            to_node: Vec::new(),
            num_links: 0,
            num_nodes: 0,
            selected_node: NILVALUE,
        }
    }
    // --------------------------
    // Internal functions
    // --------------------------

    fn select_node_by_caption(&mut self, node_caption: &str) -> Result<usize, String> {
        // let sel_node: Vec<usize> = self
        //     .node_caption
        //     .iter()
        //     .enumerate()
        //     .filter(|&(_, nc)| nc == &node_caption)
        //     .map(|(i, _)| i)
        //     .collect();

        // // println!("sel_node: {:?}", sel_node);
        // if sel_node.len() == 0 {
        //     // return an error
        //     let msg = format!("parent node caption '{}' was not found", node_caption);
        //     Err(msg)
        // } else if sel_node.len() > 1 {
        //     // return an error
        //     let msg = format!(
        //         "parent node caption '{}' is not unique, unique node caption required",
        //         node_caption
        //     );
        //     Err(msg)
        // } else {
        //     let sel_node_alt = self.node_caption_idx.get(node_caption).unwrap();
        //     println!("found node: {} | alt node: {}", sel_node[0], sel_node_alt);
        //     Ok(sel_node[0])
        // }

        let sel_node_alt = self.node_caption_idx.get(node_caption).unwrap();
        Ok(*sel_node_alt)
    }

    fn add_link(&mut self, from_node: usize, to_node: usize) {
        // Create room for the new link
        self.num_links += 1;
        self.to_node.push(NILVALUE);

        // Move the other links over to make room for the new one
        let new_var_from = self.num_links; //  - 1 is not needed, as the range used with .rev() starts excluding and needs an increment of 1 for the starting value
        let new_var_to = self.first_link[from_node + 1] + 1; //- 1; // the last - 1 is needed as range works <from> inclusive to <to> exclusive - unless it is used with .rev()
                                                             // println!("  new_var_from: {new_var_from} | new_var_to: {new_var_to}");
        for i in (new_var_to..new_var_from).step_by(1).rev() {
            self.to_node[i] = self.to_node[i - 1];
            // println!("    {i}");
        }

        // Insert the new link
        self.to_node[self.first_link[from_node + 1]] = to_node;

        // Update the FirstLink entries
        let var_from = from_node + 1;
        let var_to = self.num_nodes + 1; // + 1 is needed as range works <from> inclusive to <to> exclusive
        for i in var_from..var_to {
            self.first_link[i] = self.first_link[i] + 1;
        }
    }

    fn new_node(&mut self, caption: &str) -> usize {
        // new entry
        self.first_link.push(self.first_link[self.num_nodes]);

        self.node_caption.push(caption.to_owned());
        self.node_caption_idx
            .insert(caption.to_owned(), self.num_nodes);
        let out = self.num_nodes;
        self.num_nodes += 1;
        out
    }

    // --------------------------
    // Public functions
    // --------------------------
    pub fn add_root(&mut self, root_caption: &str) {
        // set root
        self.first_link.push(0);
        self.node_caption.push(root_caption.to_owned());
        self.node_caption_idx.insert(root_caption.to_owned(), 0);

        // set sentinel
        self.first_link.push(0);

        // set number of nodes
        self.num_nodes = 1;
    }

    pub fn add_child(&mut self, parent_node_caption: &str, child_caption: &str) {
        // select the parent node
        match self.select_node_by_caption(parent_node_caption) {
            Ok(x) => self.selected_node = x,
            Err(e) => panic!("{}", e),
        };
        // create the new node
        let node = self.new_node(child_caption);
        // println!("parent: {parent_node_caption} | child: {child_caption}");
        // add the link from the parent to the new node
        self.add_link(self.selected_node, node);
    }

    pub fn find_parent_by_caption(&mut self, node_caption: &str) -> (usize, usize) {
        // get the node index
        let node;
        match self.select_node_by_caption(node_caption) {
            Ok(x) => {
                node = x;
            }
            Err(e) => panic!("{}", e),
        };
        // let node = self.select_node_by_caption(node_caption)?;
        self.find_parent(node)
    }

    pub fn find_parent(&self, node: usize) -> (usize, usize) {
        // initialize parent and link as "we did not find a parent"
        let parent = NILVALUE;
        let link = NILVALUE;
        let mut out = (parent, link);

        // Find the link into this node
        for parent in 0..self.num_nodes {
            // the - 1 is non needed as range works <from> inclusive to <to> exclusive
            for link in self.first_link[parent]..self.first_link[parent + 1] {
                // the - 1 is non needed as range works <from> inclusive to <to> exclusive
                if self.to_node[link] == node {
                    out = (parent, link);
                    break;
                }
            }
        }
        out
    }

    pub fn find_node_by_caption(&mut self, node_caption: &str) -> usize {
        // get the node index
        match self.select_node_by_caption(node_caption) {
            Ok(x) => {
                return x;
            }
            Err(_e) => panic!("parent node must be unique is not unique!"),
        };
    }

    pub fn display_tree(&self) {
        self.display_node(0, 0, None);
    }

    pub fn display_node(&self, node: usize, parent: usize, display_node_only: Option<bool>) {
        let flg_display_node_only = display_node_only.unwrap_or(true);

        if node != parent {
            // display the node and parent
            println!(
                "{} -> {}",
                self.node_caption[parent], self.node_caption[node]
            )
        } else {
            if flg_display_node_only {
                // display the node
                println!("{}", self.node_caption[node]);
            }
        }
        // display the children
        for link in self.first_link[node]..self.first_link[node + 1] {
            // -1 in <to> argument not needed as range works <from> inclusive to <to> exclusive
            self.display_node(self.to_node[link], node, None);
        }
    }

    pub fn has_root(&self) -> bool {
        if self.num_nodes == 0 {
            false
        } else {
            true
        }
    }

    pub fn get_node_captions(&self) -> &Vec<String> {
        &self.node_caption
    }

    pub fn get_first_links(&self) -> &Vec<usize> {
        &self.first_link
    }

    pub fn get_to_nodes(&self) -> &Vec<usize> {
        &self.to_node
    }

    /// Returns the tree data as two vectors:
    /// - `(index, caption, first_link)` tuples for each entry in `first_link`
    ///   (the sentinel entry at the end uses `" "` as its caption)
    /// - `(index, to_node)` tuples for each entry in `to_node`
    pub fn get_tree(&self) -> (Vec<(usize, String, usize)>, Vec<(usize, usize)>) {
        let idx_bound = self.first_link.len() - 1;
        let first_link_caption: Vec<(usize, String, usize)> = self
            .first_link
            .iter()
            .enumerate()
            .map(|(idx, &fl)| {
                if idx == idx_bound {
                    (idx, " ".to_string(), fl)
                } else {
                    (idx, self.node_caption[idx].clone(), fl)
                }
            })
            .collect();

        let to_node: Vec<(usize, usize)> = self
            .to_node
            .iter()
            .enumerate()
            .map(|(idx, &tn)| (idx, tn))
            .collect();

        (first_link_caption, to_node)
    }

    /// Prints the raw forward-star arrays to stdout, mirroring Python's `debug_tree()`.
    pub fn debug_tree(&self) {
        println!("Index\tLabel\tFirstLink");
        let idx_bound = self.first_link.len() - 1;
        for (idx, &fl) in self.first_link.iter().enumerate() {
            if idx == idx_bound {
                println!("{}\t \t{}", idx, fl);
            } else {
                println!("{}\t{}\t{}", idx, self.node_caption[idx], fl);
            }
        }
        println!();
        println!("Index\tToNode");
        for (idx, &tn) in self.to_node.iter().enumerate() {
            println!("{}\t{}", idx, tn);
        }
    }

    /// Displays all descendants of the node identified by `node_caption`
    /// as `parent -> child` pairs (the root of the subtree itself is not printed).
    pub fn display_node_descendants(&self, node_caption: &str) {
        let node = *self
            .node_caption_idx
            .get(node_caption)
            .unwrap_or_else(|| panic!("node caption '{}' not found", node_caption));
        self.display_node(node, node, Some(false));
    }

    /// Displays the ancestor chain of the node identified by `node_caption`
    /// as `parent <- child` pairs, walking up to the root.
    pub fn display_node_ancestors(&self, node_caption: &str) {
        let node = *self
            .node_caption_idx
            .get(node_caption)
            .unwrap_or_else(|| panic!("node caption '{}' not found", node_caption));
        let (parent, _link) = self.find_parent(node);
        if parent != NILVALUE {
            println!("{} <- {}", self.node_caption[parent], node_caption);
            let parent_caption = self.node_caption[parent].clone();
            self.display_node_ancestors(&parent_caption);
        }
    }

    /// Returns all `(parent_caption, child_caption)` pairs in the tree,
    /// visited depth-first from the root.
    pub fn visit_tree(&self) -> Vec<(String, String)> {
        self.visit_node_internal(0, 0)
    }

    /// Returns all `(parent_caption, child_caption)` pairs in the subtree
    /// rooted at the node identified by `node_caption`, visited depth-first.
    pub fn visit_node_descendants(&self, node_caption: &str) -> Vec<(String, String)> {
        let node = *self
            .node_caption_idx
            .get(node_caption)
            .unwrap_or_else(|| panic!("node caption '{}' not found", node_caption));
        self.visit_node_internal(node, node)
    }

    /// Returns the ancestor chain of `node_caption` as `(parent_caption, child_caption)` pairs,
    /// starting from the immediate parent and walking up to the root.
    pub fn visit_node_ancestors(&self, node_caption: &str) -> Vec<(String, String)> {
        let node = *self
            .node_caption_idx
            .get(node_caption)
            .unwrap_or_else(|| panic!("node caption '{}' not found", node_caption));
        let (parent, _link) = self.find_parent(node);
        if parent == NILVALUE {
            Vec::new()
        } else {
            let parent_caption = self.node_caption[parent].clone();
            let mut result = vec![(parent_caption.clone(), node_caption.to_string())];
            result.extend(self.visit_node_ancestors(&parent_caption));
            result
        }
    }

    /// Depth-first recursive helper for `visit_tree` and `visit_node_descendants`.
    /// Emits `(parent_caption, child_caption)` for every edge traversed.
    fn visit_node_internal(&self, node: usize, parent: usize) -> Vec<(String, String)> {
        let mut result = Vec::new();
        if node != parent {
            result.push((
                self.node_caption[parent].clone(),
                self.node_caption[node].clone(),
            ));
        }
        for link in self.first_link[node]..self.first_link[node + 1] {
            result.extend(self.visit_node_internal(self.to_node[link], node));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pedigree() -> ForwardStar {
        let mut fstar = ForwardStar::new();
        fstar.add_root("Grandfather");
        fstar.add_child("Grandfather", "Father");
        fstar.add_child("Grandfather", "Daughter");
        fstar.add_child("Father", "Son of Father");
        fstar.add_child("Father", "Daughter of Father");
        fstar.add_child("Daughter", "Son of Daughter");
        fstar.add_child("Daughter", "Daughter of Daugther");
        fstar.add_child("Son of Father", "Son of Son of Father");
        fstar.add_child("Son of Father", "Daughter of Son of Father");
        fstar
    }

    #[test]
    #[ignore]
    fn check_fstar() {
        let mut fstar = ForwardStar::new();
        fstar.add_root("Grandfather");
        fstar.add_child("Grandfather", "Father");
        fstar.add_child("Father", "Son of Father");
        fstar.add_child("Father", "Daughter of Father");
        fstar.add_child("Grandfather", "Daughter");
        fstar.add_child("Daughter", "Son of Daughter");
        fstar.add_child("Daughter", "Daughter of Daugther");
        fstar.add_child("Son of Father", "Son of Son of Father");
        fstar.add_child("Son of Father", "Daughter of Son of Father");

        println!("This is fstar:\n{:?}", fstar);
        fstar.display_tree();
    }

    #[test]
    fn visit_tree_returns_all_edges() {
        let fstar = pedigree();
        let edges = fstar.visit_tree();
        // 8 nodes means 8 edges (root has no incoming edge, so num_nodes - 1)
        assert_eq!(edges.len(), 8);
        assert!(edges.contains(&("Grandfather".to_string(), "Father".to_string())));
        assert!(edges.contains(&("Grandfather".to_string(), "Daughter".to_string())));
        assert!(edges.contains(&("Father".to_string(), "Son of Father".to_string())));
        assert!(edges.contains(&("Father".to_string(), "Daughter of Father".to_string())));
        assert!(edges.contains(&("Daughter".to_string(), "Son of Daughter".to_string())));
        assert!(edges.contains(&("Daughter".to_string(), "Daughter of Daugther".to_string())));
        assert!(edges.contains(&("Son of Father".to_string(), "Son of Son of Father".to_string())));
        assert!(edges.contains(&("Son of Father".to_string(), "Daughter of Son of Father".to_string())));
    }

    #[test]
    fn visit_node_descendants_subtree() {
        let fstar = pedigree();
        let desc = fstar.visit_node_descendants("Daughter");
        assert_eq!(desc.len(), 2);
        assert!(desc.contains(&("Daughter".to_string(), "Son of Daughter".to_string())));
        assert!(desc.contains(&("Daughter".to_string(), "Daughter of Daugther".to_string())));
    }

    #[test]
    fn visit_node_ancestors_chain() {
        let fstar = pedigree();
        let ancestors = fstar.visit_node_ancestors("Son of Father");
        assert_eq!(ancestors.len(), 2);
        assert_eq!(ancestors[0], ("Father".to_string(), "Son of Father".to_string()));
        assert_eq!(ancestors[1], ("Grandfather".to_string(), "Father".to_string()));
    }

    #[test]
    fn visit_node_ancestors_root_is_empty() {
        let fstar = pedigree();
        let ancestors = fstar.visit_node_ancestors("Grandfather");
        assert!(ancestors.is_empty());
    }

    #[test]
    fn get_tree_structure() {
        let fstar = pedigree();
        let (flc, tn) = fstar.get_tree();
        // first_link has num_nodes + 1 entries (nodes + sentinel)
        assert_eq!(flc.len(), fstar.num_nodes + 1);
        // to_node has num_links entries
        assert_eq!(tn.len(), fstar.num_links);
        // sentinel entry uses " " as caption
        assert_eq!(flc.last().unwrap().1, " ");
    }
}
