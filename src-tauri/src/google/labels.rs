//! Eigene Labels anlegen, umbenennen, einfärben, ausblenden und löschen.
//!
//! Anders als Änderungen an Mails gehen sie direkt an Gmail und warten nicht in der Outbox: Ob
//! ein Name frei ist, weiß nur Gmail. Lokal steht das Ergebnis erst, wenn es zugestimmt hat. Wer
//! etwas ändert, hält die Sperre des Abgleichs; die der Labels ([`GoogleClient::lock_labels`])
//! kommt hier dazu, damit auch die Outbox so lange wartet.
//!
//! Gmail kennt keine Ebenen, nur Namen: `Verein/Chor` liegt unter `Verein`. Mit einem Label
//! ändern sich deshalb auch die Namen darunter. Ob Gmail sie selbst mitnimmt, sagt Google nicht.
//! Daylane benennt erst das obere um, holt die Liste neu und ändert nur, was noch den alten
//! Anfang trägt. Das obere kommt zuerst, weil Gmail einen Namen noch ablehnen kann.

use std::collections::BTreeSet;
use std::future::Future;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tokio::sync::OwnedMutexGuard;

use super::http::cost;
use super::{GoogleClient, places};
use crate::db::GmailLabel;
use crate::model::{LabelColor, LabelEdit, LabelLoss, LabelPlace, LabelVisibility, NewLabel};
use crate::provider::ProviderError;
use crate::texts;

/// So lang darf ein Name mit allen Ebenen sein. Die Angabe von Google ist von 2011.
const MAX_NAME_LENGTH: usize = 225;

/// Drosselt Gmail länger, erfährt es gleich, wer vor dem Fenster sitzt.
const PATIENCE: Duration = Duration::from_secs(10);
/// So oft versucht Daylane es nach einer kurzen Drosselung noch einmal.
const MAX_RETRIES: u32 = 5;

/// Andere Farben nimmt Gmail nicht an, weder für die Fläche noch für die Schrift.
pub(crate) const PALETTE: [&str; 113] = [
    "#000000", "#434343", "#666666", "#999999", "#cccccc", "#efefef", "#f3f3f3", "#ffffff",
    "#fb4c2f", "#ffad47", "#fad165", "#16a766", "#43d692", "#4a86e8", "#a479e2", "#f691b3",
    "#f6c5be", "#ffe6c7", "#fef1d1", "#b9e4d0", "#c6f3de", "#c9daf8", "#e4d7f5", "#fcdee8",
    "#efa093", "#ffd6a2", "#fce8b3", "#89d3b2", "#a0eac9", "#a4c2f4", "#d0bcf1", "#fbc8d9",
    "#e66550", "#ffbc6b", "#fcda83", "#44b984", "#68dfa9", "#6d9eeb", "#b694e8", "#f7a7c0",
    "#cc3a21", "#eaa041", "#f2c960", "#149e60", "#3dc789", "#3c78d8", "#8e63ce", "#e07798",
    "#ac2b16", "#cf8933", "#d5ae49", "#0b804b", "#2a9c68", "#285bac", "#653e9b", "#b65775",
    "#822111", "#a46a21", "#aa8831", "#076239", "#1a764d", "#1c4587", "#41236d", "#83334c",
    "#464646", "#e7e7e7", "#0d3472", "#b6cff5", "#0d3b44", "#98d7e4", "#3d188e", "#e3d7ff",
    "#711a36", "#fbd3e0", "#8a1c0a", "#f2b2a8", "#7a2e0b", "#ffc8af", "#7a4706", "#ffdeb5",
    "#594c05", "#fbe983", "#684e07", "#fdedc1", "#0b4f30", "#b3efd3", "#04502e", "#a2dcc1",
    "#c2c2c2", "#4986e7", "#2da2bb", "#b99aff", "#994a64", "#f691b2", "#ff7537", "#ffad46",
    "#662e37", "#ebdbde", "#cca6ac", "#094228", "#42d692", "#16a765", "#757575", "#1e53b8",
    "#007286", "#7858c3", "#c2185b", "#d93025", "#54240e", "#633e04", "#521d28", "#202124",
    "#083018",
];

/// Warum ein Label blieb, wie es war. Namen von Labels stehen in keinem der Texte.
#[derive(Debug, thiserror::Error)]
pub enum LabelError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{}", texts::folders::label_gone())]
    Missing,
    /// Ein Teil ist bei Gmail schon geschehen, dann kam `cause` dazwischen. Derselbe Schritt
    /// noch einmal bringt es zu Ende.
    #[error("{message}")]
    Unfinished {
        message: &'static str,
        cause: ProviderError,
    },
    #[error(transparent)]
    Provider(ProviderError),
}

impl From<ProviderError> for LabelError {
    fn from(e: ProviderError) -> Self {
        match e {
            ProviderError::Conflict(_) => Self::Invalid(texts::labels::name_taken()),
            ProviderError::NotFound(_) => Self::Missing,
            ProviderError::Forbidden(_) | ProviderError::Rejected(_) => {
                Self::Invalid(texts::labels::not_allowed())
            }
            e => Self::Provider(e),
        }
    }
}

/// Lehnt Gmail eine Anfrage mit einem Namen ab, liegt es an ihm: Alles andere darin ist geprüft.
fn refused_name(e: ProviderError) -> LabelError {
    match e {
        ProviderError::Rejected(_) => LabelError::Invalid(texts::labels::name_refused()),
        e => e.into(),
    }
}

/// Ob Gmail die Anfrage trotz des Fehlers ausgeführt haben kann.
fn may_have_worked(e: &ProviderError) -> bool {
    matches!(
        e,
        ProviderError::Network(_)
            | ProviderError::Unavailable(_)
            | ProviderError::InvalidResponse(_)
    )
}

/// Wiederholt eine gedrosselte Anfrage, damit ein Umbenennen nicht wegen einer kurzen Pause
/// mittendrin stehen bleibt. Das Warten selbst übernimmt [`super::budget`].
async fn patiently<T, F>(mut request: impl FnMut() -> F) -> Result<T, ProviderError>
where
    F: Future<Output = Result<T, ProviderError>>,
{
    let mut retries = 0;
    loop {
        match request().await {
            Err(ProviderError::Throttled { retry_after })
                if retry_after <= PATIENCE && retries < MAX_RETRIES =>
            {
                retries += 1;
            }
            result => return result,
        }
    }
}

impl GoogleClient {
    /// Legt ein Label an und gibt seine ID zurück.
    pub async fn create_label(&self, new: &NewLabel) -> Result<String, LabelError> {
        let mut labels = Labels::open(self).await?;
        let name = labels.full_name(&new.place)?;
        labels.require_free(&name, &BTreeSet::new())?;
        if let Some(color) = &new.color {
            require_known(color)?;
        }
        let color = new.color.as_ref();
        let wanted = GmailLabel {
            id: String::new(),
            name: name.clone(),
            kind: Some("user".to_owned()),
            list_visibility: Some(list_visibility(new.sidebar).to_owned()),
            message_visibility: Some(message_visibility(new.in_lists).to_owned()),
            text_color: color.map(|color| color.text_color.clone()),
            background_color: color.map(|color| color.background_color.clone()),
        };
        let body = request(&GmailLabel::default(), &wanted);
        let path = ["labels"];
        let answer = patiently(|| self.post(cost::CHANGE_LABEL, &path, &body)).await;
        match answer {
            Ok(answer) => labels.put(answered(wanted, answer)),
            // Der Name war eben noch frei: Steht er jetzt in der Liste, ging nur die Antwort
            // verloren.
            Err(e) if may_have_worked(&e) => {
                if labels.reload().await.is_err() || labels.named(&name).is_none() {
                    return Err(e.into());
                }
            }
            Err(e) => return Err(refused_name(e)),
        }
        labels.store().await?;
        let created = labels.named(&name).ok_or(LabelError::Missing)?;
        Ok(created.id.clone())
    }

    /// Ändert ein Label, und mit seinem Namen die der Labels darunter.
    pub async fn change_label(&self, id: &str, edit: &LabelEdit) -> Result<(), LabelError> {
        let mut labels = Labels::open(self).await?;
        let before = labels.own(id)?.clone();
        if let Some(color) = &edit.color {
            require_known(color)?;
        }
        let name = match &edit.place {
            Some(place) => labels.full_name(place)?,
            None => before.name.clone(),
        };
        let renaming = Renaming::new(&labels, &before, &name, edit)?;
        renaming.check(&labels)?;

        let wanted = edited(&before, &name, edit);
        let body = request(&before, &wanted);
        let keeps_color = if body.is_empty() {
            false
        } else {
            let after = labels.patch(wanted, &body).await.map_err(|e| {
                if body.contains_key("name") {
                    refused_name(e)
                } else {
                    e.into()
                }
            })?;
            labels.store().await?;
            edit.removes_color && after
        };

        let others = async {
            if body.contains_key("name") {
                labels.reload().await?;
            }
            for (below, name) in renaming.outdated(&labels) {
                let wanted = GmailLabel {
                    name,
                    ..below.clone()
                };
                let body = request(&below, &wanted);
                match labels.patch(wanted, &body).await {
                    // Inzwischen im Browser gelöscht.
                    Ok(_) | Err(ProviderError::NotFound(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            labels.store().await
        };
        if let Err(cause) = others.await {
            return Err(labels
                .unfinished(texts::labels::renamed_partly(), cause)
                .await);
        }
        if keeps_color {
            return Err(LabelError::Invalid(texts::labels::color_kept()));
        }
        Ok(())
    }

    /// Was mit einem Label verschwände, wie Gmail es jetzt zählt.
    pub async fn label_loss(&self, id: &str) -> Result<LabelLoss, LabelError> {
        let labels = Labels::open(self).await?;
        let label = labels.own(id)?;
        let below = labels.below(&label.name).map(|(label, _)| label.id.clone());
        Ok(LabelLoss {
            below: below.collect(),
            mails: places::count(self, id).await?,
        })
    }

    /// Löscht ein Label endgültig, samt denen darunter; die Mails bleiben. `known_below` nennt
    /// die, von denen weiß, wer zugestimmt hat. Gibt es inzwischen mehr, geschieht nichts.
    pub async fn delete_label(&self, id: &str, known_below: &[String]) -> Result<(), LabelError> {
        let mut labels = Labels::open(self).await?;
        let label = match labels.own(id) {
            // Schon weg; lokal steht das seit dem Öffnen.
            Err(LabelError::Missing) => return Ok(()),
            label => label?,
        };
        let below = labels.below(&label.name);
        let mut doomed: Vec<(usize, String)> = below
            .map(|(label, _)| (parts_of(&label.name).len(), label.id.clone()))
            .collect();
        if doomed.iter().any(|(_, id)| !known_below.contains(id)) {
            return Err(LabelError::Invalid(texts::labels::more_below()));
        }
        // Die untersten zuerst: Bricht es ab, ist nie ein oberes weg, dessen untere noch da sind.
        doomed.sort_by_key(|(depth, _)| std::cmp::Reverse(*depth));
        let last = (0, id.to_owned());
        for (n, (_, id)) in doomed.iter().chain([&last]).enumerate() {
            let path = ["labels", id];
            match patiently(|| self.delete(cost::CHANGE_LABEL, &path)).await {
                Ok(()) | Err(ProviderError::NotFound(_)) => labels.all.retain(|l| l.id != *id),
                Err(e) if n == 0 => return Err(e.into()),
                Err(e) => {
                    return Err(labels.unfinished(texts::labels::deleted_partly(), e).await);
                }
            }
            labels.store().await?;
        }
        Ok(())
    }
}

/// Die Labels bei Gmail, während Daylane sie ändert.
struct Labels<'a> {
    client: &'a GoogleClient,
    all: Vec<GmailLabel>,
    _state: OwnedMutexGuard<()>,
}

impl<'a> Labels<'a> {
    async fn open(client: &'a GoogleClient) -> Result<Self, LabelError> {
        let state = client.lock_labels().await;
        Ok(Self {
            client,
            all: patiently(|| places::fetch_labels(client)).await?,
            _state: state,
        })
    }

    async fn reload(&mut self) -> Result<(), ProviderError> {
        self.all = patiently(|| places::fetch_labels(self.client)).await?;
        Ok(())
    }

    async fn store(&self) -> Result<(), ProviderError> {
        places::store_labels(self.client, &self.all).await
    }

    /// Hält fest, wie weit es kam. Was Gmail bei `cause` noch tat, zeigt nur eine neue Liste.
    async fn unfinished(&mut self, message: &'static str, cause: ProviderError) -> LabelError {
        if let Err(e) = self.store().await {
            return e.into();
        }
        // Scheitert auch das, bringt es der nächste Abruf; nach einer Drosselung ohnehin erst er.
        if may_have_worked(&cause) {
            let _ = places::fetch_labels(self.client).await;
        }
        LabelError::Unfinished { message, cause }
    }

    fn put(&mut self, label: GmailLabel) {
        self.all.retain(|known| known.id != label.id);
        self.all.push(label);
    }

    /// Schickt die Änderung `body`, nach der das Label wie `wanted` aussehen soll. Gibt zurück,
    /// ob es danach eine eigene Farbe hat.
    async fn patch(
        &mut self,
        wanted: GmailLabel,
        body: &Map<String, Value>,
    ) -> Result<bool, ProviderError> {
        let client = self.client;
        let path = ["labels", &wanted.id];
        let answer = patiently(|| client.patch(cost::CHANGE_LABEL, &path, body)).await?;
        let after = answered(wanted, answer);
        let has_color = after.background_color.is_some();
        self.put(after);
        Ok(has_color)
    }

    /// Ein eigenes Label. Die von Gmail ändert niemand.
    fn own(&self, id: &str) -> Result<&GmailLabel, LabelError> {
        let label = self.all.iter().find(|label| label.id == id);
        let label = label.ok_or(LabelError::Missing)?;
        if !label.is_own() {
            return Err(LabelError::Invalid(texts::labels::fixed()));
        }
        Ok(label)
    }

    fn named(&self, name: &str) -> Option<&GmailLabel> {
        let parts = parts_of(name);
        self.all.iter().find(|label| parts_of(&label.name) == parts)
    }

    /// Die eigenen Labels unter dem Namen `above`, auch die tieferen, und was davon in ihrem
    /// Namen noch folgt.
    fn below(&self, above: &str) -> impl Iterator<Item = (&GmailLabel, String)> {
        let above = parts_of(above);
        let own = self.all.iter().filter(|label| label.is_own());
        own.filter_map(move |label| {
            let rest = label.name.split('/').skip(above.len()).collect::<Vec<_>>();
            is_below(&label.name, &above).then(|| (label, rest.join("/")))
        })
    }

    /// Der ganze Name an diesem Platz, falls er sich verwenden lässt.
    fn full_name(&self, place: &LabelPlace) -> Result<String, LabelError> {
        let name = place.name.trim();
        if name.is_empty() {
            return Err(LabelError::Invalid(texts::labels::no_name()));
        }
        if name.chars().any(char::is_control) {
            return Err(LabelError::Invalid(texts::labels::name_invalid()));
        }
        let name = match &place.parent_id {
            Some(id) => format!("{}/{name}", self.own(id)?.name),
            None => name.to_owned(),
        };
        if name.split('/').any(|part| part.trim().is_empty()) {
            return Err(LabelError::Invalid(texts::labels::empty_level()));
        }
        require_length(&name)?;
        Ok(name)
    }

    /// Gmail unterscheidet bei Namen Groß- und Kleinschreibung nicht. `moving` sind Labels, die
    /// ihren Namen gerade selbst abgeben.
    fn require_free(&self, name: &str, moving: &BTreeSet<&str>) -> Result<(), LabelError> {
        let parts = parts_of(name);
        let taken = self
            .all
            .iter()
            .find(|label| parts_of(&label.name) == parts && !moving.contains(label.id.as_str()));
        match taken {
            None => Ok(()),
            Some(label) if label.is_own() => Err(LabelError::Invalid(texts::labels::name_taken())),
            Some(_) => Err(LabelError::Invalid(texts::labels::name_reserved())),
        }
    }
}

/// Die Labels unter einem, das einen neuen Namen bekommt.
struct Renaming {
    id: String,
    /// Mit diesen Namen beginnen die noch, die zu ändern sind.
    former: Vec<String>,
    name: String,
}

impl Renaming {
    fn new(
        labels: &Labels<'_>,
        before: &GmailLabel,
        name: &str,
        edit: &LabelEdit,
    ) -> Result<Self, LabelError> {
        let mut former = Vec::new();
        if edit.place.is_some() {
            if is_below(name, &parts_of(&before.name)) {
                return Err(LabelError::Invalid(texts::labels::below_itself()));
            }
            former.push(before.name.clone());
            // Heißt inzwischen ein anderes so, gehören die Labels darunter zu ihm.
            former.extend(edit.former_name.clone().filter(|former| {
                labels.named(former).is_none() && !is_below(name, &parts_of(former))
            }));
        }
        Ok(Self {
            id: before.id.clone(),
            former,
            name: name.to_owned(),
        })
    }

    /// Was noch einen alten Anfang trägt, und wie es heißen soll; die oberen zuerst.
    fn outdated(&self, labels: &Labels<'_>) -> Vec<(GmailLabel, String)> {
        let below = self.former.iter().flat_map(|former| labels.below(former));
        let renamed = below.map(|(label, rest)| (label.clone(), format!("{}/{rest}", self.name)));
        let mut outdated: Vec<_> = renamed
            .filter(|(label, name)| label.id != self.id && label.name != *name)
            .collect();
        outdated.sort_by_key(|(label, _)| parts_of(&label.name));
        outdated
    }

    /// Ob jeder der neuen Namen frei und kurz genug ist; sonst bliebe es mittendrin stehen.
    fn check(&self, labels: &Labels<'_>) -> Result<(), LabelError> {
        let outdated = self.outdated(labels);
        let ids = outdated.iter().map(|(label, _)| label.id.as_str());
        let moving: BTreeSet<&str> = ids.chain([self.id.as_str()]).collect();
        if !self.former.is_empty() {
            labels.require_free(&self.name, &moving)?;
        }
        let mut names = BTreeSet::new();
        for (_, name) in &outdated {
            require_length(name)?;
            let is_free = labels.require_free(name, &moving).is_ok();
            if !is_free || !names.insert(parts_of(name)) {
                return Err(LabelError::Invalid(texts::labels::name_below_taken()));
            }
        }
        Ok(())
    }
}

/// Die Ebenen eines Namens zum Vergleichen. Ein leerer Teil, etwa in `Ablage/`, gliedert nichts;
/// so hält es auch die Oberfläche (`label-tree.ts`).
fn parts_of(name: &str) -> Vec<String> {
    let parts: Vec<String> = name.split('/').map(|p| p.trim().to_lowercase()).collect();
    if parts.iter().any(String::is_empty) {
        return vec![name.to_lowercase()];
    }
    parts
}

fn is_below(name: &str, above: &[String]) -> bool {
    let parts = parts_of(name);
    parts.len() > above.len() && parts.starts_with(above)
}

fn require_length(name: &str) -> Result<(), LabelError> {
    if name.chars().count() > MAX_NAME_LENGTH {
        return Err(LabelError::Invalid(texts::labels::name_too_long()));
    }
    Ok(())
}

fn require_known(color: &LabelColor) -> Result<(), LabelError> {
    let both = [&color.text_color, &color.background_color];
    if both.into_iter().all(|hex| PALETTE.contains(&hex.as_str())) {
        return Ok(());
    }
    Err(LabelError::Invalid(texts::labels::color_unknown()))
}

/// Das Label, wie es nach der Änderung sein soll.
fn edited(before: &GmailLabel, name: &str, edit: &LabelEdit) -> GmailLabel {
    let mut label = GmailLabel {
        name: name.to_owned(),
        ..before.clone()
    };
    if edit.removes_color {
        (label.text_color, label.background_color) = (None, None);
    } else if let Some(color) = &edit.color {
        label.text_color = Some(color.text_color.clone());
        label.background_color = Some(color.background_color.clone());
    }
    // Was schon gilt, auch ohne dass Gmail es nennt, bleibt ungesagt.
    if let Some(sidebar) = edit.sidebar
        && sidebar != before.sidebar()
    {
        label.list_visibility = Some(list_visibility(sidebar).to_owned());
    }
    if let Some(in_lists) = edit.in_lists
        && in_lists != before.in_lists()
    {
        label.message_visibility = Some(message_visibility(in_lists).to_owned());
    }
    label
}

fn list_visibility(sidebar: LabelVisibility) -> &'static str {
    match sidebar {
        LabelVisibility::Show => "labelShow",
        LabelVisibility::ShowIfUnread => "labelShowIfUnread",
        LabelVisibility::Hide => "labelHide",
    }
}

fn message_visibility(in_lists: bool) -> &'static str {
    if in_lists { "show" } else { "hide" }
}

/// Was Gmail erfahren muss, damit aus `before` das Label `wanted` wird. Was im Browser
/// eingestellt ist und niemand hier anfasste, bleibt so.
fn request(before: &GmailLabel, wanted: &GmailLabel) -> Map<String, Value> {
    let mut body = Map::new();
    if wanted.name != before.name {
        body.insert("name".to_owned(), json!(wanted.name));
    }
    if (&wanted.text_color, &wanted.background_color)
        != (&before.text_color, &before.background_color)
    {
        // Wie man eine Farbe entfernt, beschreibt Google nicht. Bei `PATCH` heißt `null` sonst:
        // das Feld leeren.
        let color = wanted.background_color.as_ref().map(
            |background| json!({ "textColor": wanted.text_color, "backgroundColor": background }),
        );
        body.insert("color".to_owned(), json!(color));
    }
    for (field, wanted, before) in [
        (
            "labelListVisibility",
            &wanted.list_visibility,
            &before.list_visibility,
        ),
        (
            "messageListVisibility",
            &wanted.message_visibility,
            &before.message_visibility,
        ),
    ] {
        if wanted != before {
            body.insert(field.to_owned(), json!(wanted));
        }
    }
    body
}

/// Das Label nach der Antwort von Gmail. Was sie nicht nennt, gilt wie gewünscht.
fn answered(wanted: GmailLabel, answer: places::Label) -> GmailLabel {
    let answer = GmailLabel::from(answer);
    let has_color = answer.background_color.is_some();
    let (text_color, background_color) = if has_color {
        (answer.text_color, answer.background_color)
    } else {
        (wanted.text_color, wanted.background_color)
    };
    GmailLabel {
        id: answer.id,
        name: if answer.name.is_empty() {
            wanted.name
        } else {
            answer.name
        },
        // Hier steht es nicht immer.
        kind: wanted.kind,
        list_visibility: answer.list_visibility.or(wanted.list_visibility),
        message_visibility: answer.message_visibility.or(wanted.message_visibility),
        text_color,
        background_color,
    }
}
