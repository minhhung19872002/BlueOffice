using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace BlueOffice.Infrastructure.Data.Migrations.Postgres
{
    /// <inheritdoc />
    public partial class Tenancy : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropIndex(
                name: "IX_Users_Subject",
                table: "Users");

            migrationBuilder.DropPrimaryKey(
                name: "PK_Addins",
                table: "Addins");

            migrationBuilder.DropIndex(
                name: "IX_AddinInstalls_AddinId_UserKey",
                table: "AddinInstalls");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "Users",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "Shares",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "ScriptSchedules",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "ScriptRuns",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "Folders",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "FileVersions",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "Files",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "CollabSessions",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "AuditEntries",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "Addins",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddColumn<string>(
                name: "TenantId",
                table: "AddinInstalls",
                type: "character varying(64)",
                maxLength: 64,
                nullable: false,
                defaultValue: "");

            migrationBuilder.AddPrimaryKey(
                name: "PK_Addins",
                table: "Addins",
                columns: new[] { "TenantId", "Id" });

            migrationBuilder.CreateIndex(
                name: "IX_Users_TenantId",
                table: "Users",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_Users_TenantId_Subject",
                table: "Users",
                columns: new[] { "TenantId", "Subject" },
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_Shares_TenantId",
                table: "Shares",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_ScriptSchedules_TenantId",
                table: "ScriptSchedules",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_ScriptRuns_TenantId",
                table: "ScriptRuns",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_Folders_TenantId",
                table: "Folders",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_FileVersions_TenantId",
                table: "FileVersions",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_Files_TenantId",
                table: "Files",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_CollabSessions_TenantId",
                table: "CollabSessions",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_AuditEntries_TenantId",
                table: "AuditEntries",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_AddinInstalls_TenantId",
                table: "AddinInstalls",
                column: "TenantId");

            migrationBuilder.CreateIndex(
                name: "IX_AddinInstalls_TenantId_AddinId_UserKey",
                table: "AddinInstalls",
                columns: new[] { "TenantId", "AddinId", "UserKey" },
                unique: true);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropIndex(
                name: "IX_Users_TenantId",
                table: "Users");

            migrationBuilder.DropIndex(
                name: "IX_Users_TenantId_Subject",
                table: "Users");

            migrationBuilder.DropIndex(
                name: "IX_Shares_TenantId",
                table: "Shares");

            migrationBuilder.DropIndex(
                name: "IX_ScriptSchedules_TenantId",
                table: "ScriptSchedules");

            migrationBuilder.DropIndex(
                name: "IX_ScriptRuns_TenantId",
                table: "ScriptRuns");

            migrationBuilder.DropIndex(
                name: "IX_Folders_TenantId",
                table: "Folders");

            migrationBuilder.DropIndex(
                name: "IX_FileVersions_TenantId",
                table: "FileVersions");

            migrationBuilder.DropIndex(
                name: "IX_Files_TenantId",
                table: "Files");

            migrationBuilder.DropIndex(
                name: "IX_CollabSessions_TenantId",
                table: "CollabSessions");

            migrationBuilder.DropIndex(
                name: "IX_AuditEntries_TenantId",
                table: "AuditEntries");

            migrationBuilder.DropPrimaryKey(
                name: "PK_Addins",
                table: "Addins");

            migrationBuilder.DropIndex(
                name: "IX_AddinInstalls_TenantId",
                table: "AddinInstalls");

            migrationBuilder.DropIndex(
                name: "IX_AddinInstalls_TenantId_AddinId_UserKey",
                table: "AddinInstalls");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "Users");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "Shares");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "ScriptSchedules");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "ScriptRuns");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "Folders");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "FileVersions");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "Files");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "CollabSessions");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "AuditEntries");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "Addins");

            migrationBuilder.DropColumn(
                name: "TenantId",
                table: "AddinInstalls");

            migrationBuilder.AddPrimaryKey(
                name: "PK_Addins",
                table: "Addins",
                column: "Id");

            migrationBuilder.CreateIndex(
                name: "IX_Users_Subject",
                table: "Users",
                column: "Subject",
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_AddinInstalls_AddinId_UserKey",
                table: "AddinInstalls",
                columns: new[] { "AddinId", "UserKey" },
                unique: true);
        }
    }
}
