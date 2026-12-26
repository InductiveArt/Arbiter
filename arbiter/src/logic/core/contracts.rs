use std::collections::BTreeMap;
use std::path::Path;

use crate::logic::core::definition::Def;
use crate::logic::core::generated::Origin;

// What the contracts of the repository define, for the code generated from
// one to answer by. A definition is told by its place in the graph.
#[derive(Default)]
pub struct Contracts<'graph> {
    // Each contract's definitions, by its file.
    defined: BTreeMap<&'graph Path, Vec<(usize, &'graph Def)>>,
}

impl<'graph> Contracts<'graph> {
    pub fn of(defs: &'graph [Def]) -> Contracts<'graph> {
        let mut contracts = Contracts::default();
        for (place, def) in defs.iter().enumerate() {
            if def
                .file
                .extension()
                .is_some_and(|extension| extension == "proto")
            {
                let held = contracts.defined.entry(&def.file).or_default();
                held.push((place, def));
            }
        }
        contracts
    }

    // Every definition of the contracts a generated file was written from:
    // the contract a path names from the module holding it, or each one
    // sitting in the folder a package spells.
    pub fn definitions(&self, origin: &Origin) -> Vec<(usize, &'graph Def)> {
        let written_from = |file: &Path| match origin {
            Origin::Contract(contract) => file.ends_with(contract),
            Origin::Package(package) => file
                .parent()
                .is_some_and(|folder| folder.ends_with(package)),
        };
        self.defined
            .iter()
            .filter(|(file, _)| written_from(file))
            .flat_map(|(_, held)| held.iter().copied())
            .collect()
    }

    // The definitions a name offered by the code generated from an origin
    // stands for. A generator offers a definition under its own name, and what
    // it adds to one under names opening with it, so a name stands for the
    // longest one it opens with: `OrderStatusSchema` is of `OrderStatus`,
    // never of `Order`.
    pub fn named(&self, origin: &Origin, name: &str) -> Vec<usize> {
        let mut opening = self.definitions(origin);
        opening.retain(|(_, def)| name.starts_with(&def.name));
        let longest = opening.iter().map(|(_, def)| def.name.len()).max();
        opening.retain(|(_, def)| Some(def.name.len()) == longest);
        opening.into_iter().map(|(place, _)| place).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Contracts;
    use crate::logic::core::definition::Def;
    use crate::logic::core::definition::Definition;
    use crate::logic::core::generated::Origin;

    fn contract(path: &str) -> Origin {
        Origin::Contract(path.to_string())
    }

    fn defs(places: &[(&str, &str)]) -> Vec<Def> {
        places
            .iter()
            .map(|(file, name)| {
                let read = Definition::read(name.to_string(), 1, &[]);
                Def::placed(read, PathBuf::from(file), 0, 0)
            })
            .collect()
    }

    #[test]
    fn a_generated_name_stands_for_the_longest_name_it_opens_with() {
        let defs = defs(&[
            ("contracts/shop/v1/order.proto", "Order"),
            ("contracts/shop/v1/order.proto", "OrderStatus"),
            ("contracts/shop/v1/order.proto", "OrderService"),
            ("web/src/order.ts", "OrderStatusSchema"),
        ]);
        let contracts = Contracts::of(&defs);
        for (name, places) in [
            ("Order", vec![0]),
            ("OrderSchema", vec![0]),
            ("OrderStatus", vec![1]),
            ("OrderStatusSchema", vec![1]),
            ("OrderServiceClient", vec![2]),
            ("OrderServiceASGIApplication", vec![2]),
            ("Ordering", vec![0]),
            ("add_OrderService", vec![]),
            ("Orde", vec![]),
        ] {
            assert_eq!(
                contracts.named(&contract("shop/v1/order.proto"), name),
                places,
                "{name}"
            );
        }
    }

    #[test]
    fn a_contract_is_told_by_whole_segments_of_its_path() {
        let defs = defs(&[
            ("contracts/shop/v1/order.proto", "Order"),
            ("contracts/shop/v2/order.proto", "Order"),
            ("contracts/shop/v1/reorder.proto", "Order"),
            ("order.proto", "Order"),
        ]);
        let contracts = Contracts::of(&defs);
        let named = |path: &str| contracts.named(&contract(path), "Order");
        assert_eq!(named("shop/v1/order.proto"), [0]);
        assert_eq!(named("v2/order.proto"), [1]);
        assert_eq!(named("order.proto"), [0, 1, 3]);
        assert!(named("shop/v3/order.proto").is_empty());
    }

    #[test]
    fn a_package_is_told_by_the_folder_its_contracts_sit_in() {
        let defs = defs(&[
            ("contracts/reshop/v1/order.proto", "Order"),
            ("contracts/shop/v1/order.proto", "Order"),
            ("contracts/shop/v1/line.proto", "OrderLine"),
            ("contracts/shop/v2/order.proto", "Order"),
        ]);
        let contracts = Contracts::of(&defs);
        let package = |folder: &str| Origin::Package(PathBuf::from(folder));
        assert_eq!(contracts.named(&package("shop/v1"), "Order"), [1]);
        assert_eq!(contracts.named(&package("shop/v1"), "OrderLine"), [2]);
        assert_eq!(contracts.named(&package("v1"), "Order"), [0, 1]);
        assert!(contracts.named(&package("shop"), "Order").is_empty());
    }
}
