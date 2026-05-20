// Inbound port lives in the composition root as the concrete `ArgosClient`
// struct — there's no separate trait because middlewares always hold a
// concrete `ArgosClient` (cloned cheaply via Arc<Inner>).
