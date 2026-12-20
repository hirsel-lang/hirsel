use crate::Action;
use crate::requests::*;

#[derive(Debug)]
pub struct CommandSpec {
    pub name: &'static str,
    pub(super) usage: &'static str,
    pub(super) first_day: bool,
    pub(super) description: &'static str,
    pub(crate) contract: hirsel_host_tools::envelope::ContractMode,
    pub exits: crate::Exits,
    pub(super) schema: &'static dyn CommandSchema,
}

#[derive(Debug)]
pub struct Request<T> {
    pub command: &'static CommandSpec,
    pub options: Vec<T>,
    pub positional: Option<String>,
    pub arguments: Vec<String>,
    pub option_words: Vec<String>,
}

impl<T> Request<T> {
    pub fn rerun(&self) -> Vec<String> {
        let mut argv = vec!["hirsel".to_owned()];
        argv.extend(self.command.name.split(' ').map(str::to_owned));
        argv.extend(self.positional.iter().chain(&self.arguments).cloned());
        argv.extend_from_slice(&self.option_words);
        argv
    }
}

#[derive(Clone, Debug)]
pub enum NoOption {}

#[derive(Debug)]
pub enum Invocation {
    SettingsDescribe(Request<NoOption>),
    OpGet(Request<OpGetOption>),
    OpInspect(Request<InspectOption>),
    Help(Request<HelpOption>),
    Version(Request<VersionOption>),
    Upgrade(Request<UpgradeOption>),
    Toolchain(Request<ToolchainOption>),
    ConfigExport(Request<ConfigExportOption>),
    DataCheck(Request<DataCheckOption>),
    LockInspect(Request<LockInspectOption>),
    ConfigVectorPackage(Request<NoOption>),
    ComputeParity(Request<ComputeParityOption>),
    Compiler(Request<CompilerOption>),
    Simple(Request<NoOption>),
    Lsp(Request<NoOption>),
    RegistryKeygen(Request<RegistryKeygenOption>),
    Publish(Request<PublishOption>),
    RegistryAdmin(Request<RegistryAdminOption>),
    Add(Request<AddOption>),
    Update(Request<UpdateOption>),
    Remove(Request<RemoveOption>),
    Audit(Request<AuditOption>),
    Assets(Request<AssetsOption>),
    Vendor(Request<VendorOption>),
    Cache(Request<CacheOption>),
    PrepareClosure(Request<PrepareClosureOption>),
    Attach(Request<AttachOption>),
    ProfileQuery(Request<ProfileQueryOption>),
    ProfileExport(Request<ProfileExportOption>),
    ProfileSnapshot(Request<NoOption>),
    Symbolize(Request<NoOption>),
    Coverage(Request<CoverageOption>),
    Lean(Request<LeanOption>),
    Adopt(Request<AdoptOption>),
    Retire(Request<RetireOption>),
    Up(Request<UpOption>),
    Host(Request<HostOption>),
    HostReady(Request<HostReadyOption>),
    Login(Request<LoginOption>),
    HostPair(Request<HostPairOption>),
    OperatorKeys(Request<OperatorKeysOption>),
    OperatorRevoke(Request<OperatorKeysOption>),
    HostQuota(Request<QuotaOption>),
    Fleet(Request<FleetOption>),
    FleetPlace(Request<FleetPlaceOption>),
    Front(Request<FrontOption>),
    Secret(Request<SecretOption>),
    Launcher(Request<LauncherOption>),
    Deploy(Request<DeployOption>),
    Observe(Request<ObserveOption>),
    Decide(Request<DecideOption>),
    Call(Request<CallOption>),
    Mcp(Request<McpOption>),
    Dev(Request<DevOption>),
    DevControl(Request<DevControlOption>),
    DevToken(Request<DevTokenOption>),
    Store(Request<StoreOption>),
    Serve(Request<ServeOption>),
    Sdk(Request<SdkOption>),
    TapeCapture(Request<TapeCaptureOption>),
    Tape(Request<TapeOption>),
    New(Request<NewOption>),
    Fmt(Request<FmtOption>),
    Explain(Request<ExplainOption>),
    Search(Request<SearchOption>),
    Info(Request<InfoOption>),
    Docs(Request<DocsOption>),
    Eval(Request<EvalOption>),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Flag {
    pub names: &'static [&'static str],
    pub description: &'static str,
}

pub(super) struct Switch(pub Flag);
pub(super) struct Value(pub Flag, pub &'static str);

impl Switch {
    pub const fn bind<T>(self, option: T, multiplicity: Multiplicity) -> Argument<T> {
        Argument {
            flag: self.0,
            kind: Kind::Switch(option),
            multiplicity,
        }
    }
}

impl Value {
    pub const fn bind<T>(self, parse: fn(String) -> T, multiplicity: Multiplicity) -> Argument<T> {
        Argument {
            flag: self.0,
            kind: Kind::Value(self.1, parse),
            multiplicity,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Multiplicity {
    Once,
    Repeatable,
    LastWins,
}

#[derive(Debug)]
pub enum ParseError {
    UnknownCommand(String),
    Arguments(String),
    Duplicate { option: &'static str },
}

impl ParseError {
    pub fn into_detail(self) -> String {
        match self {
            Self::UnknownCommand(name) => format!("unknown command `{name}`"),
            Self::Arguments(detail) => detail,
            Self::Duplicate { option, .. } => format!("{option} given twice"),
        }
    }
}

impl From<String> for ParseError {
    fn from(detail: String) -> Self {
        Self::Arguments(detail)
    }
}

#[derive(Debug)]
pub(super) struct Argument<T> {
    pub flag: Flag,
    pub kind: Kind<T>,
    pub multiplicity: Multiplicity,
}

#[derive(Debug)]
pub(super) enum Kind<T> {
    Switch(T),
    Value(&'static str, fn(String) -> T),
    Help,
    OptionalWait(fn(Option<std::time::Duration>) -> T, Option<fn() -> T>),
    OptionalMem(
        &'static str,
        fn(hirsel_core_ids::prof_settings::MemMode) -> T,
    ),
    Refuse(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Positionals {
    Namespace,
    None,
    One,
    Pair,
    OneOrPair,
    Many,
    Operation,
    Tail,
}

pub(super) trait CommandSchema: std::fmt::Debug + Sync {
    fn parse(
        &self,
        command: &'static CommandSpec,
        arguments: &mut dyn Iterator<Item = String>,
    ) -> Result<Action, ParseError>;

    fn positionals(&self) -> Positionals;

    fn write_help(&self, out: &mut String);
}

#[derive(Debug)]
pub(super) struct Schema<T: 'static> {
    pub positionals: Positionals,
    pub options: &'static [Argument<T>],
    pub wrap: fn(Request<T>) -> Invocation,
}
