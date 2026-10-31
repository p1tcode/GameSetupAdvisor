use gamesetupadvisor::{launch, model::*, privacy::PrivatePath, rules};

#[derive(serde::Deserialize)]
pub struct ManualInput {
    pub id: String,
    pub path: String,
    pub launch_options: String,
    pub environment: Vec<String>,
}

pub fn input() -> ManualInput {
    serde_json::from_str(include_str!("../fixtures/phase1/manual.json")).unwrap()
}

pub fn report() -> Report {
    let input = input();
    let mut profile = launch::parse(&input.launch_options, &input.environment);
    profile.runner.origin = Origin::Manual;
    rules::assess(&Registration {
        id: GameId::try_from(input.id).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new(input.path.into()).unwrap(),
        profile,
    })
    .unwrap()
}
