"""Produce the working-tree and published inputs the public-API gate compares.

The generated listing is produced by the pinned tool in the working tree, which
builds rustdoc JSON under Cargo's target and cache directories and can access
the network when Cargo needs missing dependencies. The published comparison is
a separate effectful operation with its own published-comparison cache:
:func:`fetch_published_comparison` runs the tool's ``diff`` subcommand with
``CARGO_NET_OFFLINE=false`` and returns a structured
:class:`public_api_outcome.PublishedComparison` carrying either the parsed delta
or its failure. Neither function decides a gate status or writes a recording.
"""

import typing as typ

from public_api_commands import (
    CommandError,
    ToolVersionError,
    run_listing,
    run_published_diff,
    run_version_query,
)
from public_api_outcome import (
    GenerationError,
    ListingFailure,
    PublishedCommandFailure,
    PublishedComparison,
    PublishedParseFailure,
    ToolVersionFailure,
)
from public_api_surface import PublishedDiffError, parse_published_diff

if typ.TYPE_CHECKING:
    from public_api_cache import CacheEnvironment
    from public_api_invocation import PublicApiInvocation


def build_working_tree_listing(
    invocation: PublicApiInvocation,
    tool_version: str,
) -> str:
    """
    Run the pinned tool and return the generated listing.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    str
        The generated public-API listing.

    Raises
    ------
    GenerationError
        If the tool version is wrong or the listing cannot be produced, with
        the failure recorded as structured data for the caller to report.
    """
    try:
        run_version_query(invocation, tool_version)
        return run_listing(invocation)
    except ToolVersionError as error:
        raise GenerationError(
            ToolVersionFailure(
                expected=error.expected,
                found=error.found,
                pinned=tool_version,
            )
        ) from error
    except CommandError as error:
        raise GenerationError(
            ListingFailure(
                outcome=error.outcome,
                command=error.command,
                stderr=error.stderr,
            )
        ) from error


def fetch_published_comparison(
    invocation: PublicApiInvocation,
    cache: CacheEnvironment,
) -> PublishedComparison:
    """Fetch and parse the published-release diff for *invocation*.

    This is the gate's explicit registry and published-cache step: it runs the
    pinned tool's ``diff`` subcommand with ``CARGO_NET_OFFLINE=false``, which
    may download the published crate into the injected cache directory. A
    failure is returned as a structured
    :class:`public_api_outcome.PublishedFailure`.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    cache : CacheEnvironment
        The injected environment and home directory for the published cache.

    Returns
    -------
    PublishedComparison
        The parsed delta, or the structured failure that prevented it.
    """
    try:
        output = run_published_diff(invocation, cache)
    except CommandError as error:
        return PublishedComparison(
            failure=PublishedCommandFailure(error=error),
        )
    try:
        diff = parse_published_diff(output)
    except PublishedDiffError as error:
        return PublishedComparison(
            failure=PublishedParseFailure(error=error),
        )
    return PublishedComparison(diff=diff)
