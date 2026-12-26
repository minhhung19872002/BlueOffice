using Xunit;

namespace BlueOffice.Tests;

/// <summary>
/// Fact that needs a real PostgreSQL server: skipped (not passed) when <c>BO_TEST_POSTGRES</c> holds no connection string.
/// CI starts a server and sets the variable.
/// </summary>
public sealed class PostgresFactAttribute : FactAttribute
{
    /// <summary>Sets <see cref="FactAttribute.Skip"/> without a configured server.</summary>
    public PostgresFactAttribute()
    {
        if (string.IsNullOrEmpty(AdminConnection))
        {
            Skip = "BO_TEST_POSTGRES is not set: PostgreSQL integration test skipped.";
        }
    }

    /// <summary>Connection string of a role that may create databases.</summary>
    public static string? AdminConnection => Environment.GetEnvironmentVariable("BO_TEST_POSTGRES");
}
