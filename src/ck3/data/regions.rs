use crate::block::Block;
use crate::db::{Db, DbKind};
use crate::everything::Everything;
use crate::game::GameFlags;
use crate::item::{Item, ItemLoader};
use crate::report::{ErrorKey, err, fatal};
use crate::token::Token;
use crate::validate::validate_color;
use crate::validator::Validator;

#[derive(Clone, Debug)]
pub struct Region {
    generates_prosperity_modifiers: bool,
}

inventory::submit! {
    ItemLoader::Normal(GameFlags::Ck3, Item::Region, Region::add)
}

impl Region {
    pub fn add(db: &mut Db, key: Token, block: Block) {
        let generates_prosperity_modifiers = block
            .get_field_value("generate_prosperity_modifiers")
            .is_some_and(|v| v.as_str().eq_ignore_ascii_case("yes"));
        db.add(Item::Region, key, block, Box::new(Self { generates_prosperity_modifiers }));
    }
}

impl DbKind for Region {
    fn has_property(
        &self,
        _key: &Token,
        _block: &Block,
        property: &str,
        _data: &Everything,
    ) -> bool {
        property == "generate_prosperity_modifiers" && self.generates_prosperity_modifiers
    }

    fn validate(&self, key: &Token, block: &Block, data: &Everything) {
        let mut vd = Validator::new(block, data);
        // TODO: figure out when a region needs to be localized.
        // Probably when it's tooltipped for geographical_region or when the gui code does GetName
        data.mark_used(Item::Localization, key.as_str());

        vd.field_bool("generate_prosperity_modifiers");
        if self.generates_prosperity_modifiers {
            for suffix in ["_prosperity_growth", "_prosperity_growth_factor"] {
                let modif = format!("{key}{suffix}");
                data.verify_exists_implied(Item::ModifierFormat, &modif, key);
            }
        }

        vd.field_bool("graphical");
        for field in ["province_modifier", "county_modifier"] {
            if let Some(modifier) = vd.field_value(field) {
                data.verify_exists(Item::Modifier, modifier);
                data.database.validate_property_use(
                    Item::Modifier,
                    modifier,
                    data,
                    modifier,
                    field,
                );
            }
        }
        vd.field_validated_block("color", validate_color);
        vd.advice_field("should_remember_counties_order", "removed in 1.20");
        vd.field_validated_list("counties", |token, data| {
            if !token.starts_with("c_") {
                let msg = "only counties can be listed in the counties field";
                err(ErrorKey::Validation).msg(msg).loc(token).push();
            }
            data.verify_exists(Item::Title, token);
        });
        vd.field_validated_list("duchies", |token, data| {
            if !token.starts_with("d_") {
                let msg = "only duchies can be listed in the duchies field";
                err(ErrorKey::Validation).msg(msg).loc(token).push();
            }
            data.verify_exists(Item::Title, token);
        });
        vd.field_validated_list("hegemonies", |token, data| {
            if !token.starts_with("h_") {
                let msg = "only hegemonies can be listed in the hegemonies field";
                err(ErrorKey::Validation).msg(msg).loc(token).push();
            }
            data.verify_exists(Item::Title, token);
        });
        vd.field_validated_list("empires", |token, data| {
            if !token.starts_with("e_") {
                let msg = "only empires can be listed in the empires field";
                err(ErrorKey::Validation).msg(msg).loc(token).push();
            }
            data.verify_exists(Item::Title, token);
        });
        vd.field_validated_list("kingdoms", |token, data| {
            if !token.starts_with("k_") {
                let msg = "only kingdoms can be listed in the kingdoms field";
                err(ErrorKey::Validation).msg(msg).loc(token).push();
            }
            data.verify_exists(Item::Title, token);
        });
        vd.field_list_items("provinces", Item::Province);
        vd.field_validated_list("regions", |token, data| {
            if !data.item_exists(Item::Region, token.as_str()) {
                let msg =
                    format!("{} {} not defined in {}", Item::Region, token, Item::Region.path());
                let info = "this will cause a crash";
                fatal(ErrorKey::Crash).strong().msg(msg).info(info).loc(token).push();
            }
        });
    }
}
