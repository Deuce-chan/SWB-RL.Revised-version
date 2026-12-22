
        SELECT c.card_id, c.card_set_id, c.class_id, cl.name,
               n.name, c.cost, t.name, c.attack, c.life,
               r.keywords, r.support_level, (cs.is_collectible = 1 OR (c.card_id IN (10131320) AND EXISTS (SELECT 1 FROM card_sets enabled WHERE enabled.id=10010 AND enabled.is_collectible=1))),
               (
                   SELECT GROUP_CONCAT(ordered.text, char(30))
                   FROM (
                       SELECT st.text
                       FROM skill_texts st
                       WHERE st.card_id = c.card_id
                       ORDER BY st.position
                   ) AS ordered
               ),
               c.tribe_id, c.tribe_name,
               (
                   SELECT GROUP_CONCAT(ordered.ability_keyword, char(30))
                   FROM (
                       SELECT ca.ability_keyword
                       FROM card_abilities ca
                       WHERE ca.card_id = c.card_id
                       ORDER BY ca.ability_keyword
                   ) AS ordered
               )
        , c.type_id FROM cards c
        JOIN card_sets cs ON cs.id = c.card_set_id
        JOIN classes cl ON cl.id = c.class_id
        JOIN card_names n ON n.card_id = c.card_id AND n.language = 'zh-CN'
        JOIN card_types t ON t.id = c.type_id
        JOIN rule_support r ON r.card_id = c.card_id
     ORDER BY c.card_id
