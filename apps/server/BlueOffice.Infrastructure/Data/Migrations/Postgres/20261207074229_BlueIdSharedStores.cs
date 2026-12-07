using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace BlueOffice.Infrastructure.Data.Migrations.Postgres
{
    /// <inheritdoc />
    public partial class BlueIdSharedStores : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "BlueIdEventJtis",
                columns: table => new
                {
                    Jti = table.Column<string>(type: "character varying(256)", maxLength: 256, nullable: false),
                    SeenAt = table.Column<long>(type: "bigint", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_BlueIdEventJtis", x => x.Jti);
                });

            migrationBuilder.CreateTable(
                name: "BlueIdEventSeqs",
                columns: table => new
                {
                    Subject = table.Column<string>(type: "character varying(600)", maxLength: 600, nullable: false),
                    Seq = table.Column<long>(type: "bigint", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_BlueIdEventSeqs", x => x.Subject);
                });

            migrationBuilder.CreateTable(
                name: "BlueIdRevocations",
                columns: table => new
                {
                    Key = table.Column<string>(type: "character varying(600)", maxLength: 600, nullable: false),
                    Reason = table.Column<string>(type: "character varying(64)", maxLength: 64, nullable: false),
                    Toe = table.Column<long>(type: "bigint", nullable: false),
                    ExpiresAt = table.Column<long>(type: "bigint", nullable: true)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_BlueIdRevocations", x => x.Key);
                });

            migrationBuilder.CreateIndex(
                name: "IX_BlueIdEventJtis_SeenAt",
                table: "BlueIdEventJtis",
                column: "SeenAt");

            migrationBuilder.CreateIndex(
                name: "IX_BlueIdRevocations_ExpiresAt",
                table: "BlueIdRevocations",
                column: "ExpiresAt");
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "BlueIdEventJtis");

            migrationBuilder.DropTable(
                name: "BlueIdEventSeqs");

            migrationBuilder.DropTable(
                name: "BlueIdRevocations");
        }
    }
}
